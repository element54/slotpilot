#!/usr/bin/env bash
# Waits for a service at an address and checks that it serves its built-in
# UI and handbook: packaging/test/smoke.sh http://127.0.0.1:18080
set -euo pipefail

url=${1:?usage: smoke.sh <url>}
for _ in $(seq 1 60); do
  if page=$(curl -fsS --max-time 5 "$url/" 2> /dev/null); then
    grep -q '<title>SlotPilot</title>' <<< "$page"
    # Not only the page, also what it loads.
    script=$(grep -o '/assets/[^"]*\.js' <<< "$page" | head -n 1)
    curl -fsS --max-time 5 -o /dev/null "$url$script"
    docs=$(curl -fsS --max-time 5 "$url/docs/")
    grep -q 'SlotPilot Handbook</title>' <<< "$docs"
    echo "$url answers: $(curl -fsS --max-time 5 "$url/api/about" | head -c 200)"
    exit 0
  fi
  sleep 0.5
done
echo "no service at $url" >&2
exit 1
