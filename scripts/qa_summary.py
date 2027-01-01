#!/usr/bin/env python3
"""Exercise the production summary function on entirely fictional, timestamped evidence.
Examples in qa_summary.md. Python stdlib only. No ASR, Telegram or remote APIs.
"""
import argparse
import hashlib
import ipaddress
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import time
import sys
import tempfile
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts"
SEEDS = json.loads((SCRIPT / "qa_summary_cases.json").read_text(encoding="utf-8"))
BASELINE = "efd68730441d4b98c319d86108bc6066701bceba"
FILL = ("Дежурный аккуратно занёс номер осмотра в журнал, пересчитал пустые листы и "
        "расставил рядом коробки с карандашами. Никаких новых наблюдений во время обхода не было.")
BULLET = re.compile(r"^\s*(?:[-*•▪‣–]|\d{1,2}[.)])\s+")
HEAD = re.compile(r"^\s*(?:#{1,4}\s*)?[*_]*(?:(?:главн(?:ый|ая|ое)|основн(?:ой|ая))\s+)?(?:тезис|мысль|суть|о ч[её]м(?: ролик)?|кратко|главное)\b", re.I)
END = re.compile(r"^\s*(?:#{1,4}\s*)?[*_]*(?:вывод|итог|заключение)\b", re.I)

def evidence(case):
    lines = []
    for line in case.get("segments", []):
        if line == "{FILL}":
            # 12k+ Unicode code points overall: tests chunk boundaries with distinct final evidence.
            lines.extend(FILL for _ in range(40))
        else:
            lines.append(line)
    segments = [{"start": .12 + i * 4, "end": 3.9 + i * 4, "text": s}
                for i, s in enumerate(lines)]
    return {"transcript":{"language":case["lang"], "segments":segments},
            "visual":{"frames":[{"slide_number":i,"ocr_text":line} for i,line in enumerate(case.get("slides",[]),1)]}}

def grade(case, out):
    lines = [line.strip() for line in out.splitlines() if line.strip()]
    points = [line for line in lines if BULLET.match(line)]
    checks = {}
    checks["russian"] = len(re.findall(r"[А-Яа-яЁё]", out)) >= (7 if case.get("no_data") else 35)
    for name, patt in case["required"].items():
        checks[name] = bool(re.search(patt,out,re.I|re.S))
    for patt in case.get("banned",[]):
        checks["not: " + patt] = not re.search(patt,out,re.I)
    if case.get("no_data"):
        checks["no fabricated bullets"] = not points
        return checks
    h = [i for i,line in enumerate(lines) if HEAD.match(line)]
    end = [i for i,line in enumerate(lines) if END.match(line)]
    checks["one opening thesis"] = h == [0] or (h == [1] and lines[0].lower() == "пересказ позиции автора (не проверка фактов).")
    checks["appropriate point count" if case.get("sparse") else "3-5 bullet points"] = (1 if case.get("sparse") else 3) <= len(points) <= 5
    checks["one closing conclusion"] = len(end)==1 and end[0] > 0 and not any(BULLET.match(x) for x in lines[end[0]+1:])
    front = re.split(r"(?m)^\s*(?:[-*•]|\d[.)])\s+",out, maxsplit=1)[0]
    checks["opening topic in thesis"] = bool(re.search(case["thesis"],front,re.I))
    if "ordered" in case:
        body = "\n".join(points)
        first = re.search(case["ordered"][0],body,re.I)
        # Find in the evidence bullets, not in introductory/closing generalizations.
        checks["chronology in bullets"] = bool(first and re.search(case["ordered"][1],body[first.end():],re.I))
    checks["not fallback excerpts"] = not re.search(r"избранные фрагменты|выбранные фрагменты|не пересказ|прямые цитаты|недоступ.{0,30}пересказ",out,re.I)
    return checks

def self_test():
    good = "Тезис: метки не ускоряют прорастание семян.\n- В обеих ёмкостях было по восемь семян.\n- Всходы появились на шестой день.\n- Метки удобны для записей.\nВывод: ускорения не обнаружено."
    assert all(grade(SEEDS["seed-at-start"],good).values())
    assert all(grade(SEEDS["seed-at-start"],"Пересказ позиции автора (не проверка фактов).\n"+good).values())
    assert not all(grade(SEEDS["seed-at-start"],"PLUM-SATURN-93").values())
    assert not grade(SEEDS["seed-at-start"],good.replace("шестой","восьмой"))["исход опыта"]
    assert all(grade(SEEDS["empty"],"Недостаточно данных: нет распознанной речи или описаний кадров.").values())
    assert sum(len(s["text"]) for s in evidence(SEEDS["long-begin-middle-end"])["transcript"]["segments"]) > 12000
    for addr in ("https://example.com/v1","http://127.0.0.1.evil.invalid/v1","http://user:pass@localhost/v1","http://localhost/v1?q=abc"):
        try: loopback(addr)
        except ValueError: pass
        else: raise AssertionError("unsafe endpoint accepted")
    print("PASS rubric self-test (no model was evaluated)")

def loopback(s):
    url = urlsplit(s)
    try: loc = ipaddress.ip_address(url.hostname or "").is_loopback
    except ValueError: loc = url.hostname == "localhost"
    if not (loc and url.scheme=="http" and not (url.username or url.password or url.query or url.fragment) and url.path.rstrip("/")=="/v1"):
        raise ValueError("Only a bare http://loopback:port/v1 provider is accepted")
    return s

def run(args):
    # Keep only compiler/OS essentials. Do not copy Telegram, cloud or user tokens.
    allowed = ["PATH","SystemRoot","WINDIR","COMSPEC","HOME","USERPROFILE","APPDATA",
               "LOCALAPPDATA","TEMP","TMP","TMPDIR","LANG","LC_ALL","HOMEDRIVE",
               "HOMEPATH","PATHEXT","CARGO_HOME","RUSTUP_HOME","RUSTUP_TOOLCHAIN",
               "PROCESSOR_ARCHITECTURE","NUMBER_OF_PROCESSORS","INCLUDE","LIB","LIBPATH",
               "VCINSTALLDIR","VCToolsInstallDir","WindowsSdkDir","WindowsSDKVersion",
               "UniversalCRTSdkDir","UCRTVersion","SYSTEMDRIVE","PROGRAMFILES",
               "ProgramFiles(x86)","PROGRAMDATA","ProgramW6432"]
    env = {k:os.environ[k] for k in allowed if k in os.environ}
    env["NO_PROXY"]="*"
    env["TEXT_PROJECT_ROOT"]=str(ROOT)
    if args.endpoint:
        if args.baseline: raise ValueError("Frozen baseline never calls a model")
        env.update(SUMMARY_API_BASE=loopback(args.endpoint),SUMMARY_MODEL=args.model)
        if "SUMMARY_API_KEY" in os.environ: env["SUMMARY_API_KEY"]=os.environ["SUMMARY_API_KEY"]
    selected = args.case or list(SEEDS)
    with tempfile.TemporaryDirectory(prefix="readtok-qa-rust-") as tmp:
        stage=Path(tmp)
        (stage/"src").mkdir()
        (stage/"scripts").mkdir()
        # Copy only source and dependency metadata, never .env, an active exe, data or credentials.
        names=["Cargo.toml","Cargo.lock","src/asr.rs","src/text_analysis.rs","scripts/asr_worker.py"]
        for name in names:
            content=(subprocess.check_output(["git","-C",str(ROOT),"show",BASELINE+":"+name])
                     if args.baseline else (ROOT/name).read_bytes())
            (stage/name).write_bytes(content)
        shutil.copyfile(SCRIPT/"qa_summary_driver.rs",stage/"src/main.rs")
        # A dedicated build directory, never overwrite the executable running the bot.
        target=Path(tempfile.gettempdir()) / "readtok-summary-qa-target"
        env["CARGO_TARGET_DIR"]=str(target)
        subprocess.run(["cargo","build","--offline","--locked","--quiet"],cwd=stage,env=env,check=True)
        exe=target/"debug"/("transcribe-tiktok-for-adhd"+(".exe" if os.name=="nt" else ""))
        results=[]
        report={"mode":"frozen-excerpts" if args.baseline else ("explicit-loopback" if args.endpoint else "current-no-provider"),"summary_source_sha256":hashlib.sha256((stage/"src/text_analysis.rs").read_bytes()).hexdigest(),"fixture_sha256":hashlib.sha256((SCRIPT/"qa_summary_cases.json").read_bytes()).hexdigest(),"cases":results}
        # Own this new report for the entire run. Persist each success/error so a later
        # transport failure cannot silently erase evidence from completed cases.
        output = Path(args.report).open("x", encoding="utf-8") if args.report else None
        try:
            for name in selected:
                case=SEEDS[name]
                started=time.monotonic()
                try:
                    proc=subprocess.run([str(exe)] + (["--baseline-translate"] if args.baseline else []),
                                        input=json.dumps(evidence(case)).encode(),stdout=subprocess.PIPE,
                                        cwd=stage,env=env,check=True,timeout=args.timeout)
                    body=json.loads(proc.stdout)
                    checks=grade(case,body)
                except (subprocess.CalledProcessError,subprocess.TimeoutExpired,ValueError) as err:
                    body=""
                    checks={"generated answer ("+type(err).__name__+")":False}
                results.append({"case":name,"answer":body,"checks":checks,"manual_check":case["review"],
                                "elapsed_seconds":round(time.monotonic()-started,2)})
                if output:
                    output.seek(0)
                    json.dump(report,output,ensure_ascii=False,indent=2)
                    output.truncate(); output.flush()
                print(("%s: %d/%d" % (name,sum(bool(v) for v in checks.values()),len(checks)))+
                      ("" if all(checks.values()) else " | missing: "+", ".join(k for k,v in checks.items() if not v)), flush=True)
        finally:
            if output: output.close()
        return 0 if all(all(r["checks"].values()) for r in results) else 1

if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--self-test",action="store_true")
    p.add_argument("--baseline",action="store_true",help="Fetch exact local git files at the pre-change baseline, without network")
    p.add_argument("--endpoint",help="Explicit localhost OpenAI-compatible provider; never a public endpoint")
    p.add_argument("--model",default="readtok-summary")
    p.add_argument("--case",action="append",choices=SEEDS)
    p.add_argument("--timeout",type=float,default=1800,help="Seconds per fixture including all hierarchy requests")
    p.add_argument("--report",help="Write new JSON with actual outputs and review prompts; existing file is never overwritten")
    args=p.parse_args()
    if args.self_test: self_test()
    else: sys.exit(run(args))
