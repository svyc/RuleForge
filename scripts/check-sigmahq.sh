#!/usr/bin/env bash
# Smoke test against unmodified, pinned public SigmaHQ rules.
set -euo pipefail

bin="${1:-./target/release/ruleforge}"
dataset=docs/examples/datasets/sigmahq_smoke.jsonl
revision=ddf1d4f87fd283513ac1dbf7e178c8a4064047df
base="https://raw.githubusercontent.com/SigmaHQ/sigma/$revision/rules"
work=$(mktemp -d)
trap 'rm -f -- "$work"/rules/*.yml "$work"/baseline.json "$work"/fp.json; rmdir -- "$work"/rules "$work"' EXIT
mkdir "$work/rules"

fetch_rule() {
  local source=$1 checksum=$2
  local destination="$work/rules/${source##*/}"
  curl --proto '=https' --fail --silent --show-error --location --max-time 30 \
    "$base/$source" --output "$destination"
  printf '%s  %s\n' "$checksum" "$destination" | sha256sum --check --status
}

fetch_rule windows/process_creation/proc_creation_win_whoami_priv_discovery.yml 551440eda804b85d85b68f2b283058ab8286c3c3b1da06c262ca1437fa2558a7
fetch_rule windows/process_creation/proc_creation_win_whoami_groups_discovery.yml 9811f214ced5d77bc91b9ba4656513fd488a4c98e25f058fd43c3b86cb190cc1
fetch_rule linux/process_creation/proc_creation_lnx_grep_os_arch_discovery.yml 0f2b9c818e3248ec64bcc2964d7d3958dd0c868075c7cb20658b919f0da0c596

"$bin" baseline create --rules "$work/rules" --dataset "$dataset" -o "$work/baseline.json"
"$bin" fp analyze --rules "$work/rules" --dataset "$dataset" --format json > "$work/fp.json"

# Observed matches, checked independently of the expected alert labels.
jq -e '
  (.rules | map({key: .rule_ref, value: [.outcomes | to_entries[] |
    select(.value == "match") | .key]}) | from_entries) == {
      "97a80ec7-0e2f-4d05-9ef4-65760e634f6b": ["win-audit", "win-priv", "win-priv-original"],
      "bd8b828d-0dca-48e1-8a63-8a58ecf2644f": ["win-groups"],
      "d27ab432-2199-483f-a297-03633c05bae6": ["linux-arch", "linux-maintenance"]
    }' "$work/baseline.json"
jq -e '
  .schema_version == 1 and .event_count == 8
  and all(.rules[]; .coverage == "measured" and (has("values") | not))
  and (.rules | map(.matrix)) == [
    {tp: 2, fp: 1, tn: 2, fn: 0, errors: 0, excluded: 3},
    {tp: 1, fp: 0, tn: 4, fn: 0, errors: 0, excluded: 3},
    {tp: 1, fp: 1, tn: 1, fn: 0, errors: 0, excluded: 5}
  ]' "$work/fp.json"
printf 'SigmaHQ %s: 3 rules and 8 synthetic events verified.\n' "$revision"
