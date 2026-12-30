"""Desenha o ícone do ByTune (assets/app/bytune.ico). Precisa do Pillow: python ferramentas/icone.py"""

from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

PASTA = Path(__file__).resolve().parent.parent / "assets" / "app"
# As mesmas barras de assets/icones/marca.svg: (começo, altura), em 24 partes.
BARRAS = [(3.0, 6), (8.2, 16), (13.4, 10), (18.6, 4)]
LARGURA = 3.4


def degrade(lado, cima, baixo):
    faixa = Image.new("RGBA", (1, lado))
    for y in range(lado):
        t = y / (lado - 1)
        faixa.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(cima, baixo)))
    return faixa.resize((lado, lado))


def grande(lado):
    """Vidro escuro com fio claro na borda, desenhado 4x maior e reduzido."""
    n = lado * 4
    margem, raio = n * 0.04, n * 0.225
    caixa = (margem, margem, n - margem, n - margem)
    forma = Image.new("L", (n, n), 0)
    ImageDraw.Draw(forma).rounded_rectangle(caixa, raio, fill=255)
    vidro = degrade(n, (52, 49, 66, 255), (11, 10, 16, 255))
    # Reflexo largo no alto, como a luz batendo no vidro.
    brilho = Image.new("L", (n, n), 0)
    ImageDraw.Draw(brilho).ellipse((-n * 0.25, -n * 0.75, n * 1.25, n * 0.42), fill=30)
    brilho = brilho.filter(ImageFilter.GaussianBlur(n * 0.09))
    vidro.alpha_composite(Image.merge("RGBA", [Image.new("L", (n, n), 255)] * 3 + [brilho]))
    fio = Image.new("L", (n, n), 0)
    ImageDraw.Draw(fio).rounded_rectangle(caixa, raio, outline=255, width=max(4, round(n * 0.009)))
    fio = ImageChops.multiply(fio, degrade(n, (150,) * 4, (50,) * 4).getchannel("R"))
    vidro.alpha_composite(Image.merge("RGBA", [Image.new("L", (n, n), 255)] * 3 + [fio]))

    barras = Image.new("L", (n, n), 0)
    d = ImageDraw.Draw(barras)
    escala = n * 0.77 / 24
    esquerda = n / 2 - 12.5 * escala
    for x, altura in BARRAS:
        x0, meia = esquerda + x * escala, altura * escala / 2
        d.rounded_rectangle((x0, n / 2 - meia, x0 + LARGURA * escala, n / 2 + meia), LARGURA * escala / 2, fill=255)
    halo = barras.filter(ImageFilter.GaussianBlur(n * 0.035)).point(lambda v: v * 0.35)
    vidro.alpha_composite(Image.merge("RGBA", [Image.new("L", (n, n), 255)] * 3 + [halo]))
    vidro.paste(degrade(n, (255, 255, 255, 255), (206, 204, 220, 255)), mask=barras)

    final = Image.new("RGBA", (n, n))
    final.paste(vidro, mask=forma)
    return final.resize((lado, lado), Image.Resampling.LANCZOS)


def pequeno(lado, barra, vao, alturas):
    """Até 32 px as barras caem em pixels inteiros; reduzir o desenho grande borraria tudo."""
    n = lado * 8
    fundo = Image.new("L", (n, n), 0)
    ImageDraw.Draw(fundo).rounded_rectangle((0, 0, n - 1, n - 1), n * 0.22, fill=255)
    icone = Image.new("RGBA", (n, n))
    icone.paste(degrade(n, (58, 55, 73, 255), (18, 17, 25, 255)), mask=fundo)
    icone = icone.resize((lado, lado), Image.Resampling.LANCZOS)
    d = ImageDraw.Draw(icone)
    x = (lado - (4 * barra + 3 * vao)) // 2
    for altura in alturas:
        y = (lado - altura) // 2
        d.rectangle((x, y, x + barra - 1, y + altura - 1), fill=(255, 255, 255, 255))
        x += barra + vao
    return icone


PEQUENOS = {
    16: (2, 1, (4, 12, 8, 4)),
    20: (2, 2, (6, 14, 10, 4)),
    24: (3, 2, (6, 16, 10, 4)),
    32: (4, 3, (8, 22, 14, 6)),
}

if __name__ == "__main__":
    PASTA.mkdir(parents=True, exist_ok=True)
    imagens = [pequeno(lado, *medidas) for lado, medidas in PEQUENOS.items()]
    imagens += [grande(lado) for lado in (40, 48, 64, 128, 256)]
    imagens[-1].save(
        PASTA / "bytune.ico", append_images=imagens[:-1], sizes=[i.size for i in imagens]
    )
    imagens[-1].save(PASTA / "bytune.png", optimize=True)
