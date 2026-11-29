#!/usr/bin/env bash
# Runs the Kani or the Verus proofs under a memory cap and a time cap. Kani 0.68.0 and
# CBMC 6.11.0 have no memory option, and macOS refuses `ulimit -v`, so this script
# watches the run and ends it when it passes a cap. Adapted from php2rust's
# scripts/prove.sh and snyk-watch's scripts/kani.sh.
#
# Use: scripts/prove.sh kani --harness NAME   (one harness per run)
#      scripts/prove.sh verus
#
# Caps: PROVE_SOLVER_MB (default 1024) is the resident memory of the solver processes in
# the run (cbmc, kissat, cadical, z3, cvc5, bitwuzla); PROVE_MAX_SECONDS (default 600) is
# the wall time. Verus also passes the solver cap to Z3, which enforces it itself.
#
# shortcut: the cap reads resident memory, which macOS lowers when it compresses memory
# under pressure; read `footprint` instead when a run passes the cap unseen on a Mac that
# is already short of memory.
set -euo pipefail

SOLVER_MB=${PROVE_SOLVER_MB:-1024}
MAX_SECONDS=${PROVE_MAX_SECONDS:-600}

cd "$(dirname "$0")/.."
tool=${1:-}
shift || true
case "$tool" in
kani)
    case " $* " in
    *" -j"* | *" --jobs"*)
        echo "prove.sh: -j runs proofs at the same time; leave it out" >&2
        exit 2
        ;;
    esac
    if pgrep -x cbmc >/dev/null; then
        echo "prove.sh: a cbmc process is already running; never run two Kani runs at once" >&2
        exit 2
    fi
    # The is_valid proof stubs `write`, and stubbing is still unstable in Kani 0.68.
    command=(env CARGO_BUILD_JOBS=2 cargo kani -Z stubbing "$@")
    ;;
verus)
    # civil_from_days needs more than the default solver budget of 10.
    command=(verus verus/calendar.rs --crate-type=lib --smt-option "memory_max_size=$SOLVER_MB"
        --num-threads 1 --rlimit 60 "$@")
    ;;
*)
    echo "use: scripts/prove.sh kani|verus [arguments]" >&2
    exit 2
    ;;
esac

# Job control gives the run its own process group, and one signal ends the group.
set -m
"${command[@]}" &
run=$!
# KILL follows TERM because a stopped process does not act on TERM; the script must
# not return while a solver still runs.
trap 'kill -- -"$run" 2>/dev/null || true; sleep 2; kill -KILL -- -"$run" 2>/dev/null || true' EXIT

peak=0
SECONDS=0
while kill -0 "$run" 2>/dev/null; do
    used=$(ps -Ao pgid=,rss=,comm= | awk -v group="$run" \
        '$1 == group && $3 ~ /(cbmc|kissat|cadical|z3|cvc5|bitwuzla)$/ { sum += $2 }
         END { print int(sum / 1024) }')
    if ((used > peak)); then
        peak=$used
    fi
    if ((used > SOLVER_MB || SECONDS > MAX_SECONDS)); then
        echo "prove.sh: stopped at ${used} MB solver memory after ${SECONDS} s (caps: ${SOLVER_MB} MB, ${MAX_SECONDS} s)" >&2
        exit 1
    fi
    sleep 0.2
done

status=0
wait "$run" || status=$?
trap - EXIT
echo "prove.sh: solver peak ${peak} MB in ${SECONDS} s"
exit "$status"
