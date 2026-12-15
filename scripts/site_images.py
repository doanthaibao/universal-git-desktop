#!/usr/bin/env python3
"""Makes the website's images from the app's icon and a README screenshot:
the favicon, the touch icon, and the 1200x630 card shown when a link to the
site is shared. Run it after the icon or the screenshots change.

    python3 scripts/site_images.py
"""
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ICON = "crates/mergeline-app/assets/icon.png"
SHOT = "docs/screenshots/agent.png"


def font(size, bold=False):
    for path in ["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc"]:
        try:
            f = ImageFont.truetype(path, size)
            if bold:
                try:
                    f.set_variation_by_name("Bold")
                except Exception:
                    pass
            return f
        except Exception:
            continue
    return ImageFont.load_default()


def main():
    icon = Image.open(ICON).convert("RGBA")
    icon.resize((64, 64), Image.LANCZOS).save("site/icon-64.png", optimize=True)
    icon.resize((180, 180), Image.LANCZOS).save("site/icon-180.png", optimize=True)

    W, H = 1200, 630
    card = Image.new("RGB", (W, H), (25, 25, 25))
    shot = Image.open(SHOT).convert("RGB")
    shot = shot.resize((900, int(900 * shot.height / shot.width)), Image.LANCZOS)
    mask = Image.new("L", shot.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle([0, 0, shot.width - 1, shot.height - 1], 18, fill=255)
    shadow = Image.new("RGBA", (shot.width + 80, shot.height + 80), (0, 0, 0, 0))
    ImageDraw.Draw(shadow).rounded_rectangle([40, 50, shot.width + 40, shot.height + 50], 18, fill=(0, 0, 0, 200))
    shadow = shadow.filter(ImageFilter.GaussianBlur(24))
    card.paste(shadow, (480, 130), shadow)
    card.paste(shot, (520, 170), mask)
    small = icon.resize((96, 96), Image.LANCZOS)
    card.paste(small, (58, 58), small)
    draw = ImageDraw.Draw(card)
    draw.text((64, 178), "Universal Git", font=font(64, True), fill=(232, 232, 232))
    draw.text((64, 250), "Desktop", font=font(64, True), fill=(232, 232, 232))
    draw.text((64, 352), "Your Git work and your", font=font(28), fill=(163, 163, 163))
    draw.text((64, 390), "reviews, in one window.", font=font(28), fill=(163, 163, 163))
    draw.text((64, 470), "GitHub · GitLab · Bitbucket", font=font(22, True), fill=(110, 168, 255))
    draw.text((64, 506), "Free for macOS · AI agents built in", font=font(22), fill=(163, 163, 163))
    card.save("site/og.png", optimize=True)
    print("wrote site/icon-64.png, site/icon-180.png, site/og.png")


if __name__ == "__main__":
    main()
