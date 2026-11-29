<?php

/**
 * Writes src/tables.rs from the PHP library, so the Rust tables never drift from the PHP constants.
 *
 * Usage: php tools/generate.php <path to a StringManipulation checkout> > src/tables.rs
 *
 * The letter ranges come from the running PHP's PCRE2, so they match \p{L} as that PHP sees it.
 */

declare(strict_types=1);

$arguments = $_SERVER['argv'] ?? [];
$root = is_array($arguments) ? ($arguments[1] ?? null) : null;
if (!is_string($root)) {
    fwrite(STDERR, "Usage: php tools/generate.php <path to StringManipulation>\n");
    exit(1);
}

/**
 * Reads one mapping constant of the PHP library, which keeps them in @internal classes.
 *
 * @return array<array-key, string>
 */
function mapping(string $constant): array
{
    $mapping = constant('MarjovanLier\StringManipulation\\' . $constant);
    if (!is_array($mapping) || array_filter($mapping, is_string(...)) !== $mapping) {
        fwrite(STDERR, "{$constant} is not a map of strings\n");
        exit(1);
    }

    return $mapping;
}

require $root . '/src/AccentNormalization.php';
require $root . '/src/UnicodeMappings.php';

$mappings = [
    'search_words' => mapping('AccentNormalization::SEARCH_WORDS_MAPPING'),
    'accents' => mapping('AccentNormalization::ACCENT_MAPPING'),
    'utf8_ansi' => mapping('UnicodeMappings::UTF8_ANSI2'),
];

$version = trim((string) shell_exec('git -C ' . escapeshellarg($root) . ' describe --tags --always'));

/** Escapes bytes for a Rust byte string literal. */
function bytes(string $value): string
{
    $out = '';
    foreach (str_split($value) as $byte) {
        $code = ord($byte);
        $out .= match (true) {
            $byte === '"' => '\\"',
            $byte === '\\' => '\\\\',
            $code >= 0x20 && $code < 0x7F => $byte,
            default => sprintf('\\x%02X', $code),
        };
    }

    return 'b"' . $out . '"';
}

/**
 * Emits a longest-match lookup for one strtr() mapping, as PHP's strtr() applies it.
 *
 * @param array<array-key, string> $mapping
 */
function table(string $name, array $mapping): string
{
    $pairs = [];
    foreach ($mapping as $key => $value) {
        $key = (string) $key;
        if ($key === '') {
            continue; // strtr() ignores an empty key.
        }

        foreach ([$key, $value] as $part) {
            if (!mb_check_encoding($part, 'UTF-8')) {
                fwrite(STDERR, "{$name}: " . bin2hex($part) . " is not valid UTF-8\n");
                exit(1);
            }
        }

        $pairs[$key] = $value;
    }

    // Keys group by length, longest first, as strtr() tries the longest key; each group sorts by
    // its packed key for a binary search.
    $groups = [];
    // For each first byte, one bit per key length that starts with it: bit 0 for length 1.
    $lengths = array_fill(0, 256, 0);
    foreach ($pairs as $key => $value) {
        if (strlen($key) > 8) {
            fwrite(STDERR, "{$name}: the key " . bin2hex($key) . " does not pack into 64 bits\n");
            exit(1);
        }

        $first = ord($key[0]);
        $lengths[$first] = ($lengths[$first] ?? 0) | (1 << (strlen($key) - 1));
        // The "x" keeps PHP from turning a numeric hex key such as "20" into an integer.
        $groups[strlen($key)]['x' . bin2hex($key)] = bytes($value);
    }

    krsort($groups);
    $rows = '';
    foreach ($groups as $length => $entries) {
        ksort($entries, SORT_STRING);
        $rows .= "        ({$length}, &[\n";
        foreach ($entries as $prefixed => $value) {
            $hex = substr($prefixed, 1);
            $packed = implode('_', str_split(str_pad($hex, (int) ceil(strlen($hex) / 4) * 4, '0', STR_PAD_LEFT), 4));
            $rows .= "            (0x{$packed}, {$value}),\n";
        }

        $rows .= "        ]),\n";
    }

    $upper = strtoupper($name);
    $lengthRows = implode("\n", array_map(
        static fn (array $row): string => '        ' . implode(', ', array_map(
            static fn (int $bits): string => sprintf('0x%02X', $bits),
            $row,
        )) . ',',
        array_chunk($lengths, 16),
    ));

    return <<<RUST
        /// The `{$name}` mapping of the PHP library.
        pub(crate) const {$upper}: Mapping = Mapping {
            lengths: [
        {$lengthRows}
            ],
            groups: &[
        {$rows}    ],
        };


        RUST;
}

/** Emits the code point ranges that PCRE2 matches with \p{L}. */
function letters(): string
{
    $ranges = [];
    $start = null;
    for ($cp = 0; $cp <= 0x110000; $cp++) {
        $isLetter = $cp < 0x110000
            && ($cp < 0xD800 || $cp > 0xDFFF)
            && preg_match('/\p{L}/u', mb_chr($cp, 'UTF-8')) === 1;
        if ($isLetter && $start === null) {
            $start = $cp;
        } elseif (!$isLetter && $start !== null) {
            $ranges[] = sprintf('(0x%04X, 0x%04X)', $start, $cp - 1);
            $start = null;
        }
    }

    return "/// The inclusive code point ranges of Unicode general category L, as PCRE2 matches `\\p{L}`.\n"
        . 'pub(crate) const LETTERS: &[(u32, u32)] = &[' . implode(', ', $ranges) . "];\n";
}

echo "// @generated by tools/generate.php from StringManipulation {$version}, PHP " . PHP_VERSION
    . ', PCRE2 ' . PCRE_VERSION . ". Do not edit.\n\n"
    . "//! The PHP library's character mappings and PCRE2's letter table, generated by `tools/generate.php`.\n\n"
    . "use crate::mapping::Mapping;\n\n";
foreach ($mappings as $name => $mapping) {
    echo table($name, $mapping);
}

echo letters();
