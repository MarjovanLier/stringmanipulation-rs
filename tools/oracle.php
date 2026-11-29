<?php

/**
 * Answers calls to the PHP library, one JSON line in and one JSON line out, for the Rust parity test.
 *
 * Usage: php tools/oracle.php <path to a StringManipulation checkout>
 *
 * Each input line is {"method": "<name>", "arguments": [...]}. Every string is hex, so invalid
 * UTF-8 survives JSON, and a list stands for a PHP array of strings. Each output line is
 * {"result": "<hex>"} for a string or {"result": true|false} for a boolean.
 */

declare(strict_types=1);

use MarjovanLier\StringManipulation\StringManipulation;

$arguments = $_SERVER['argv'] ?? [];
$root = is_array($arguments) ? ($arguments[1] ?? null) : null;
if (!is_string($root)) {
    fwrite(STDERR, "Usage: php tools/oracle.php <path to StringManipulation>\n");
    exit(1);
}

require $root . '/src/AccentNormalization.php';
require $root . '/src/UnicodeMappings.php';
require $root . '/src/StringManipulation.php';

/**
 * Turns a hex string, or a list of them, back into bytes.
 *
 * @return list<string>|string
 */
function decode(mixed $value): array|string
{
    if (is_array($value)) {
        return array_values(array_map(static fn (mixed $item): string => (string) hex2bin(is_string($item) ? $item : ''), $value));
    }

    return (string) hex2bin(is_string($value) ? $value : '');
}

while (($line = fgets(STDIN)) !== false) {
    $call = json_decode($line, associative: true, flags: JSON_THROW_ON_ERROR);
    $method = is_array($call) ? ($call['method'] ?? null) : null;
    $values = is_array($call) ? ($call['arguments'] ?? null) : null;
    if (!is_string($method) || !is_array($values) || !method_exists(StringManipulation::class, $method)) {
        fwrite(STDERR, "Not a call: {$line}");
        exit(1);
    }

    try {
        $result = new ReflectionMethod(StringManipulation::class, $method)->invoke(null, ...array_map(decode(...), $values));
        $answer = ['result' => is_string($result) ? bin2hex($result) : $result];
    } catch (Throwable $throwable) {
        // A NUL byte in a date makes PHP throw a ValueError; the Rust port answers false there.
        $answer = ['thrown' => $throwable::class];
    }

    echo json_encode($answer, JSON_THROW_ON_ERROR), "\n";
}
