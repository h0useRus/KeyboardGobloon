"""Sentences for the running-text check of auto-switching and typo fixing (kbg-core corpus.rs).

    python tools/eval-text.py

Writes target/pack-data/text-<code>-<kind>.txt, one sentence per line, nothing of it in the
repository:
  everyday  Tatoeba (CC BY 2.0)
  web       Universal Dependencies: English EWT (e-mails, reviews, forums, blogs), Russian Taiga
            (social media, blogs, news); CC BY-SA 4.0
  tech      the README files of the crates in the local cargo registry (English only)
  docs      Node.js (MIT) and Kubernetes (CC BY 4.0) documentation (English only): the words in
            packs/en/tech.txt were not picked from it
"""

import bz2
import random
import re
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "target" / "pack-data"
LIMIT = 20_000
TATOEBA = "https://downloads.tatoeba.org/exports/per_language/{0}/{0}_sentences.tsv.bz2"
NODE = "https://raw.githubusercontent.com/nodejs/node/v22.12.0/doc/api/{}.md"
KUBERNETES = (
    "https://raw.githubusercontent.com/kubernetes/website/snapshot-initial-v1.31/"
    "content/en/docs/concepts/{}.md"
)
UD = "https://raw.githubusercontent.com/UniversalDependencies/{}/master/{}"

# Characters of printed text that people type another way.
TYPED = str.maketrans({
    "“": '"', "”": '"', "„": '"', "«": '"', "»": '"', "’": "'", "‘": "'", "—": "-", "–": "-",
    "\u00a0": " ", "\u202f": " ", "\u2009": " ", "\u00ad": None, "\u0301": None,
})


def get(url):
    with urllib.request.urlopen(url, timeout=60) as r:
        return r.read()


def write(code, kind, sentences):
    clean = {re.sub(r"\s+", " ", s.translate(TYPED).replace("…", "...")).strip() for s in sentences}
    # Sorted first: the same sample every time.
    clean = sorted(s for s in clean if s)
    random.Random(1).shuffle(clean)
    path = OUT / f"text-{code}-{kind}.txt"
    path.write_text("\n".join(clean[:LIMIT]) + "\n", encoding="utf-8", newline="\n")
    print(path.name, min(len(clean), LIMIT), "of", len(clean))


def everyday(code, tatoeba):
    lines = bz2.decompress(get(TATOEBA.format(tatoeba))).decode().splitlines()
    write(code, "everyday", (line.split("\t")[2] for line in lines))


def web(code, repo, files):
    texts = [get(UD.format(repo, f)).decode() for f in files]
    write(code, "web", (m for t in texts for m in re.findall(r"^# text = (.*)$", t, re.M)))


def markdown(kind, texts):
    sentences = []
    for text in texts:
        text = re.sub(r"```[\s\S]*?```|<[^>]*>|^\s*[|#\[!].*$|^ {4}.*$", "\n", text, flags=re.M)
        text = re.sub(r"\[([^\]]*)\]\([^)]*\)|\[([^\]]*)\]\[[^\]]*\]", r"\1\2", text)
        for paragraph in re.split(r"\n\s*\n|\n\s*[-*] ", text):
            sentences += re.split(r"(?<=[.!?]) (?=[A-Z])", re.sub(r"\s+", " ", paragraph))
    write("en", kind, (s for s in sentences if len(s.split()) >= 4))


def tech():
    paths = Path.home().glob(".cargo/registry/src/*/*/README.md")
    markdown("tech", [p.read_text(encoding="utf-8", errors="ignore") for p in paths])


def docs():
    node = ["buffer", "child_process", "cluster", "crypto", "errors", "events", "fs", "http",
            "modules", "net", "process", "stream", "url", "worker_threads"]
    kubernetes = ["architecture/nodes", "architecture/controller", "architecture/garbage-collection",
                  "workloads/pods/_index", "workloads/controllers/deployment",
                  "services-networking/service", "storage/volumes", "configuration/secret"]
    urls = [NODE.format(n) for n in node] + [KUBERNETES.format(k) for k in kubernetes]
    markdown("docs", [get(u).decode() for u in urls])


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    jobs = [
        (everyday, "en", "eng"),
        (everyday, "ru", "rus"),
        (web, "en", "UD_English-EWT", [f"en_ewt-ud-{p}.conllu" for p in ("train", "dev", "test")]),
        (web, "ru", "UD_Russian-Taiga",
         [f"ru_taiga-ud-{p}.conllu" for p in ("train-a", "train-b", "train-c", "train-d", "train-e", "dev", "test")]),
        (tech,),
        (docs,),
    ]
    with ThreadPoolExecutor(4) as pool:
        for done in [pool.submit(*job) for job in jobs]:
            done.result()


if __name__ == "__main__":
    main()
