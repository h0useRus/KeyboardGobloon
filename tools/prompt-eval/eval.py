"""Compares local models as the prompt optimizer (llama.cpp's llama-server, this computer only).

python -I tools/prompt-eval/eval.py quality|text|speed[:threads] <server exe> <out folder> <name=model.gguf>...

quality: every prompt for every target on the GPU build, answers and automatic checks to <out>/<name>.json
text:    fixing mistakes and rewriting in a style, answers to <out>/<name>-text.json
speed:   a few prompts on the CPU build: load time, first word, tokens per second, memory
"""
import ctypes, json, pathlib, re, socket, subprocess, sys, time, tomllib, urllib.request
from ctypes import wintypes

HERE = pathlib.Path(__file__).resolve().parent
# The app's own (edit.rs puts them together the same way).
TEXT_RULES = HERE.parents[1] / "crates/keyboard-gobloon-settings/src/edit.toml"
TARGETS = ["claude", "chatgpt", "gemini"]


def load():
    prompts = tomllib.loads((HERE / "prompts.toml").read_text("utf-8"))["p"]
    examples = tomllib.loads((HERE / "templates/examples.toml").read_text("utf-8"))
    rules = {n: (HERE / f"templates/{n}.txt").read_text("utf-8").strip() for n in ["common", *TARGETS]}
    return prompts, examples, rules


def messages(text, target, examples, rules):
    lang = "ru" if re.search("[а-яё]", text, re.I) else "en"
    name = {"ru": "Russian", "en": "English"}[lang]
    wrap = lambda t: f"Rewrite this rough prompt. Write the result in {name}.\n<rough_prompt>\n{t}\n</rough_prompt>"
    out = [{"role": "system", "content": rules["common"] + "\n\n" + rules[target]}]
    for e in examples[lang]:
        out += [{"role": "user", "content": wrap(e["rough"])}, {"role": "assistant", "content": e[target].strip()}]
    return out + [{"role": "user", "content": wrap(text)}]


def memory(process):
    class Counters(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("faults", wintypes.DWORD)] + [
            (n, ctypes.c_size_t) for n in ("peak_ws", "ws", "a", "b", "c", "d", "pagefile", "peak_pagefile", "private")]
    c = Counters(); c.cb = ctypes.sizeof(c)
    f = ctypes.windll.psapi.GetProcessMemoryInfo
    f.argtypes = [wintypes.HANDLE, ctypes.c_void_p, wintypes.DWORD]
    f(int(process._handle), ctypes.byref(c), c.cb)
    return c.ws / 1e6, c.private / 1e6


class Server:
    def __init__(self, exe, model, gpu, log, threads):
        with socket.socket() as s:
            s.bind(("127.0.0.1", 0)); self.port = s.getsockname()[1]
        args = [exe, "-m", model, "--host", "127.0.0.1", "--port", str(self.port), "-c", "8192", "-np", "1",
                "--no-ui", "-ngl", "99" if gpu else "0", *(["-t", threads] if threads else [])]
        start = time.perf_counter()
        self.log = open(log, "wb")
        self.p = subprocess.Popen(args, stdout=self.log, stderr=self.log, creationflags=0x08000000)
        while True:
            if self.p.poll() is not None or time.perf_counter() - start > 180:
                self.stop(); raise SystemExit(f"server did not start, see {log}")
            try:
                if urllib.request.urlopen(f"http://127.0.0.1:{self.port}/health", timeout=1).status == 200: break
            except OSError: time.sleep(0.05)
        self.load = time.perf_counter() - start

    def ask(self, msgs):
        body = {"messages": msgs, "stream": True, "temperature": 0.1, "top_k": 50, "seed": 1, "max_tokens": 900,
                "repeat_penalty": 1.0, "chat_template_kwargs": {"enable_thinking": False}}
        req = urllib.request.Request(f"http://127.0.0.1:{self.port}/v1/chat/completions", json.dumps(body).encode(),
                                     {"Content-Type": "application/json"})
        start, first, text, thought, timings, why = time.perf_counter(), None, "", "", {}, None
        with urllib.request.urlopen(req, timeout=300) as r:
            for line in r:
                if not line.startswith(b"data: {"): continue
                d = json.loads(line[6:]); timings = d.get("timings") or timings
                for c in d.get("choices", []):
                    why = c.get("finish_reason") or why
                    thought += c["delta"].get("reasoning_content") or ""
                    if piece := c["delta"].get("content"):
                        first = first or time.perf_counter() - start
                        text += piece
        return dict(text=text.strip(), thought=len(thought), first=first, total=time.perf_counter() - start,
                    tps=timings.get("predicted_per_second"), pps=timings.get("prompt_per_second"),
                    n=timings.get("predicted_n"), prompt_n=timings.get("prompt_n"), stop=why)

    def stop(self):
        self.p.kill(); self.p.wait(); self.log.close()


def problems(p, target, r):
    src, out, bad = p["text"], r["text"], []
    low = out.lower()
    if not out: return ["empty"]
    if r["stop"] == "length": bad.append("ran on")
    lost = [k for k in p["keep"] if k.lower() not in low]
    if lost: bad.append("lost: " + ", ".join(lost))
    prose = re.sub(r"</?\w+>|\[[^\]]*\]", "", out)
    cyr, lat = len(re.findall("[а-яё]", prose, re.I)), len(re.findall("[a-z]", prose, re.I))
    if (cyr > lat) != p["id"].startswith("ru"): bad.append("language")
    numbers = lambda t: set(re.findall(r"\d+", t))
    new = numbers(re.sub(r"(?m)^\s*\d+[.)]\s", "", out)) - numbers(src)
    if new: bad.append("new numbers: " + ", ".join(sorted(new)))
    if "rough_prompt" in out or re.match(r"(here is|here's|вот )", low): bad.append("chatter")
    if out.startswith("```"): bad.append("fence")
    if p.get("short") and (len(out) > 3 * len(src) + 40): bad.append("too long")
    xml, md = bool(re.search(r"<(task|context|constraints|output_format)>", out)), bool(re.search(r"(?m)^#+ ", out))
    if (xml and target != "claude") or (md and target != "chatgpt"): bad.append("wrong structure")
    if xml and any(out.count(f"<{t}>") != out.count(f"</{t}>") for t in ("task", "context", "constraints", "output_format")):
        bad.append("broken tags")
    if len(re.findall(r"\[[^\]\n]{2,}\]", out)) > 3 and "xs[i]" not in out: bad.append("many placeholders")
    return bad


def text_messages(text, how, rules):
    ru = re.search("[а-яё]", text, re.I) and not re.search("[іїєґў]", text, re.I)
    rule = " ".join(r.strip() for r in (rules["common"], rules[how], ru and rules.get(f"{how}_ru"),
                                        rules["language_ru" if ru else "language"]) if r)
    return [{"role": "system", "content": rule}, {"role": "user", "content": f"<text>\n{text}\n</text>"}]


def text_run(s, name, out):
    cases = tomllib.loads((HERE / "texts.toml").read_text("utf-8"))
    rules = tomllib.loads(TEXT_RULES.read_text("utf-8"))
    ask = lambda text, how: s.ask(text_messages(text, how, rules))
    rows = []
    for c in cases["fix"]:
        r = ask(c["text"], "fix")
        plain = lambda t: t.replace("\u2019", "'").rstrip(".")
        rows.append(dict(id=c["id"], how="fix", src=c["text"], good=c["good"], same=plain(r["text"]) == plain(c["good"]), **r))
    for c in cases["style"]:
        for how in ("rephrase", "professional", "friendly", "shorter"):
            r = ask(c["text"], how)
            lost = [k for k in c["keep"] if k.lower().replace("ё", "е") not in r["text"].lower().replace("ё", "е")]
            rows.append(dict(id=c["id"], how=how, src=c["text"], lost=lost, **r))
    (out / f"{name}-text.json").write_text(json.dumps(rows, ensure_ascii=False, indent=1), "utf-8")
    fix = [r for r in rows if r["how"] == "fix"]
    print(f"{name}: fixed exactly {sum(r['same'] for r in fix)}/{len(fix)}, styles that lost a fact "
          f"{sum(bool(r.get('lost')) for r in rows)}/{len(rows) - len(fix)}", flush=True)


def main():
    mode, _, threads = sys.argv[1].partition(":")
    exe, out = sys.argv[2], pathlib.Path(sys.argv[3])
    out.mkdir(parents=True, exist_ok=True)
    prompts, examples, rules = load()
    for name, model in (a.split("=", 1) for a in sys.argv[4:]):
        s = Server(exe, model, mode != "speed", out / f"{name}-{mode}{threads}.log", threads)
        try:
            if mode == "text":
                text_run(s, name, out)
            elif mode == "quality":
                rows = []
                for t in TARGETS:
                    for p in prompts:
                        r = s.ask(messages(p["text"], t, examples, rules))
                        rows.append(dict(id=p["id"], target=t, bad=problems(p, t, r), **r))
                (out / f"{name}.json").write_text(json.dumps(rows, ensure_ascii=False, indent=1), "utf-8")
                kinds = {}
                for r in rows:
                    for b in r["bad"]: kinds[b.split(":")[0]] = kinds.get(b.split(":")[0], 0) + 1
                print(f"{name}: clean {sum(not r['bad'] for r in rows)}/{len(rows)}  {kinds}  thoughts "
                      f"{sum(r['thought'] > 0 for r in rows)}  {sum(r['total'] for r in rows):.0f} s", flush=True)
            else:
                ids = ["en-email", "ru-email", "en-capital", "ru-trip"]
                rows = [s.ask(messages(next(p for p in prompts if p["id"] == i)["text"], "claude", examples, rules)) for i in ids]
                texts = tomllib.loads(TEXT_RULES.read_text("utf-8"))
                fixes = [s.ask(text_messages(t, "fix", texts)) for t in (
                    "He dont know where is the keys, so we was waiting outside for a hour.",
                    "Мне нравиться этот город, но жить сдесь дорого и по этому мы хотим переехать.")]
                ws, private = memory(s.p)
                print(f"{name} {threads or "all"} cores: load {s.load:.1f} s, first word cold {rows[0]['first']:.1f} s ({rows[0]['prompt_n']} tokens in), "
                      f"then {', '.join(f'{r['first']:.2f}' for r in rows[1:])} s; {', '.join(f'{r['tps']:.0f}' for r in rows)} tok/s; "
                      f"whole answer {', '.join(f'{r['total']:.1f}' for r in rows)} s; fix a sentence {', '.join(f'{r['total']:.1f}' for r in fixes)} s; memory {ws:.0f} MB, private {private:.0f} MB", flush=True)
        finally:
            s.stop()


main()
