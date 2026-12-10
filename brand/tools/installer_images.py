"""Картинки мастера установки (ADR-042): боковая для первой и последней страниц и шапка
остальных. Размеры задаёт NSIS: 164x314 и 150x57, формат BMP без прозрачности.

Запуск из корня репозитория: python3 brand/tools/installer_images.py
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parents[2]
LOGO = ROOT / "brand" / "logo"
OUT = ROOT / "app" / "installer"
INK = (0x1C, 0x23, 0x60)
WHITE = (0xFF, 0xFF, 0xFF)


def fit(image, width=None, height=None):
    scale = width / image.width if width else height / image.height
    size = (round(image.width * scale), round(image.height * scale))
    return image.resize(size, Image.LANCZOS)


def sidebar():
    canvas = Image.new("RGB", (164, 314), INK)
    symbol = fit(Image.open(LOGO / "typoglot-symbol-inverse.png"), height=84)
    canvas.paste(symbol, ((164 - symbol.width) // 2, 78), symbol)
    word = fit(Image.open(LOGO / "typoglot-wordmark-inverse.png"), width=116)
    canvas.paste(word, ((164 - word.width) // 2, 190), word)
    canvas.save(OUT / "sidebar.bmp")


def header():
    canvas = Image.new("RGB", (150, 57), WHITE)
    word = fit(Image.open(LOGO / "typoglot-wordmark-color.png"), width=118)
    canvas.paste(word, ((150 - word.width) // 2, (57 - word.height) // 2), word)
    canvas.save(OUT / "header.bmp")


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    sidebar()
    header()
