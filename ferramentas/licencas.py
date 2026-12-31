"""Junta as licenças de tudo o que vai dentro do programa. Uso: python licencas.py <saida>"""
import json, pathlib, subprocess, sys

raiz = pathlib.Path(__file__).resolve().parent.parent
ALVO = "x86_64-pc-windows-msvc"


def cargo(*args):
    return subprocess.run(["cargo", *args], cwd=raiz, capture_output=True, check=True, encoding="utf-8").stdout


dados = json.loads(cargo("metadata", "--format-version", "1", "--locked", "--filter-platform", ALVO))
usados = set(cargo("tree", "--locked", "-e", "normal", "--target", ALVO, "--prefix", "none", "-f", "{p}").splitlines())
usados = {tuple(linha.split()[:2]) for linha in usados if linha}

partes = [("ByTune (MIT)", (raiz / "LICENSE").read_text("utf-8"))]
partes.append(("Space Grotesk (SIL Open Font License 1.1)", (raiz / "assets/fontes/OFL.txt").read_text("utf-8")))
partes.append(("Lucide (ISC)", (raiz / "assets/icones/LUCIDE.txt").read_text("utf-8")))
textos, sem_texto = {}, []
for p in sorted(dados["packages"], key=lambda p: p["name"]):
    if p["name"] == "bytune" or (p["name"], "v" + p["version"]) not in usados:
        continue
    titulo = f'{p["name"]} {p["version"]} ({p["license"] or "ver arquivo"})'
    pasta = pathlib.Path(p["manifest_path"]).parent
    achados = [a for a in sorted(pasta.iterdir()) if a.is_file() and a.name.upper().startswith(("LICEN", "COPYING", "NOTICE", "UNLICENSE"))]
    if not achados:
        sem_texto.append(f'{titulo} - {p["repository"] or "crates.io/crates/" + p["name"]}')
    for a in achados:
        textos.setdefault(a.read_text("utf-8", "replace").replace("\r\n", "\n").strip(), []).append(titulo)
partes += [("\n".join(dict.fromkeys(donos)), texto) for texto, donos in textos.items()]
if sem_texto:
    partes.append(("Sem arquivo de licença no pacote; valem os termos citados", "\n".join(sem_texto)))
linha = "=" * 78
saida = "\n\n".join(f"{linha}\n{t}\n{linha}\n\n{x.strip()}" for t, x in partes) + "\n"
pathlib.Path(sys.argv[1]).write_text(saida, "utf-8", newline="\r\n")
print(f"{len(usados) - 1} pacotes, {len(sem_texto)} sem texto, {len(saida) // 1024} KB")
