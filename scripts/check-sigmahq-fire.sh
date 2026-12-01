#!/usr/bin/env bash
set -euo pipefail

bin=${1:-./target/release/ruleforge}
dataset=docs/examples/datasets/sigmahq_fire.jsonl
revision=ddf1d4f87fd283513ac1dbf7e178c8a4064047df
work=$(mktemp -d)
mkdir -p "$work/rules" "$work/rules-30"
trap 'rm -rf -- "$work"' EXIT

base="https://raw.githubusercontent.com/SigmaHQ/sigma/$revision"
fetch_rule() {
  local path=$1
  curl --proto '=https' --fail --silent --show-error --location --max-time 30 \
    "$base/$path" -o "$work/rules-30/${path##*/}"
}

fetch_rule rules/windows/process_creation/proc_creation_win_whoami_priv_discovery.yml
fetch_rule rules-threat-hunting/windows/process_creation/proc_creation_win_csc_compilation.yml
fetch_rule rules-threat-hunting/windows/process_creation/proc_creation_win_curl_useragent.yml
fetch_rule rules-threat-hunting/windows/process_creation/proc_creation_win_microsoft_workflow_compiler_execution.yml
fetch_rule rules-emerging-threats/2021/Malware/BlackByte/proc_creation_win_malware_blackbyte_ransomware.yml
fetch_rule rules-emerging-threats/2023/Malware/Qakbot/proc_creation_win_malware_qakbot_rundll32_execution.yml
fetch_rule rules-emerging-threats/2025/Malware/Grixba/proc_creation_win_malware_grixba_recon.yml
fetch_rule rules-threat-hunting/windows/process_creation/proc_creation_win_powershell_susp_child_processes.yml

python3 - "$work/rules-30" "$work/rules-list.txt" <<'PY'
from pathlib import Path
import re
import sys

source = Path(sys.argv[1])
destination = Path(sys.argv[2])
paths = sorted(source.glob('*.yml'))
ids = []
for path in paths:
    text = path.read_text(errors='replace')
    match = re.search(r'^id:\s*([0-9a-fA-F-]+)', text, re.MULTILINE)
    if match:
        ids.append(match.group(1).lower())
destination.write_text('\n'.join(ids) + ('\n' if ids else ''))
PY

# Complement the explicit public subset with a fixed set of real process_creation rules.
python3 - "$revision" "$work/rules-30" <<'PY'
import json
import urllib.request
import sys
from pathlib import Path

revision = sys.argv[1]
destination = Path(sys.argv[2])
url = f'https://api.github.com/repos/SigmaHQ/sigma/git/trees/{revision}?recursive=1'
request = urllib.request.Request(url, headers={'Accept': 'application/vnd.github+json', 'User-Agent': 'RuleForge-fire-test'})
with urllib.request.urlopen(request, timeout=30) as response:
    tree = json.load(response)['tree']
paths = [item['path'] for item in tree
         if item['path'].startswith('rules/windows/process_creation/')
         and item['path'].endswith('.yml')]
for path in sorted(paths)[:22]:
    target = destination / Path(path).name
    if target.exists():
        continue
    raw = f'https://raw.githubusercontent.com/SigmaHQ/sigma/{revision}/{path}'
    with urllib.request.urlopen(raw, timeout=30) as response:
        target.write_bytes(response.read())
PY

rule_count=$(find "$work/rules-30" -name '*.yml' | wc -l)
if [[ $rule_count -lt 30 ]]; then
  printf 'expected at least 30 downloaded rules, got %s\n' "$rule_count" >&2
  exit 1
fi

"$bin" validate --rules "$work/rules-30" >"$work/validate.txt"
cat "$work/validate.txt"

# Run one synthetic benign event against the 30-rule corpus. It is a compatibility test,
# not a measurement of real-world recall or false-positive rate.
synthetic="$work/benign.jsonl"
cat > "$synthetic" <<'JSON'
{"schema_version":1,"event_id":"fire-benign-001","event":{"Image":"C:\\Windows\\System32\\notepad.exe","OriginalFileName":"NOTEPAD.EXE","CommandLine":"notepad.exe benign.txt","ParentImage":"C:\\Windows\\explorer.exe","ParentCommandLine":"explorer.exe"},"labels":{"classification":"benign","origin":"synthetic"}}
JSON

status=0
"$bin" test --rules "$work/rules-30" --dataset "$synthetic" --report-dir "$work/report" >/dev/null 2>&1 || status=$?
if [[ $status -eq 2 ]]; then
  printf 'some real SigmaHQ rule or the corpus produced an input error: ' >&2
  cat "$work/report/report.json" 2>/dev/null || true
  exit 1
fi

python3 - "$work/report/report.json" "$rule_count" <<'PY'
import json
import sys

report = json.load(open(sys.argv[1]))
rule_count = int(sys.argv[2])
print(f"SigmaHQ public fire test: {rule_count} real rules, {report['dataset']['event_count']} synthetic event")
print("rules without diagnostics:", len(report['rules']))
PY
