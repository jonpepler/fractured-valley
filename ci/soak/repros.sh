#!/usr/bin/env bash
# WO31 CI policy (b): run every repro test; fail only on a failing test NOT in
# fv-soak/known-failures.tsv. Known ones are reported every run; a known one
# that now passes is flagged so its line is removed in the fixing commit.
set -u
cd "$(dirname "$0")/../../spikes/rust-core"
known=$(grep -v '^#' fv-soak/known-failures.tsv | cut -f1 | grep . | sort -u)
out=$(cargo test --release -p fv-soak --test repros -- --test-threads 1 2>&1); echo "$out" | grep -E '^test |test result'
failed=$(echo "$out" | sed -n 's/^test \(.*\) \.\.\. FAILED$/\1/p' | sort -u)
passed=$(echo "$out" | sed -n 's/^test \(.*\) \.\.\. ok$/\1/p' | sort -u)
new=$(comm -23 <(echo "$failed" | grep .) <(echo "$known" | grep .))
for t in $(comm -12 <(echo "$failed" | grep .) <(echo "$known" | grep .)); do echo "KNOWN (filed, still failing): $t"; done
# Each open bug's age and owner, oldest first: the list is not where bugs live.
grep -v '^#' fv-soak/known-failures.tsv | grep . | awk -F'\t' '{print $7 "\t" $6 "\t" $4}' | sort -u -k1,1 -k2,2n | awk -F'\t' '!seen[$2]++' | while IFS=$'\t' read -r filed bug owner; do
  echo "OPEN bug $bug, $(( ($(date +%s) - $(date -d "$filed" +%s)) / 86400 )) days since $filed: $owner"
done
for t in $(comm -12 <(echo "$passed" | grep .) <(echo "$known" | grep .)); do echo "::warning::$t now passes: remove its line from fv-soak/known-failures.tsv"; done
cat fv-soak/known-gaps/*.tsv | grep -v '^#' | grep . | while IFS=$'\t' read -r t f o w; do echo "GAP (expected to fail, $o): $t, waiting for $w"; done
if [ -n "$new" ]; then for t in $new; do echo "::error::NEW failing repro test: $t"; done; exit 1; fi
echo "repros: no new failures"
