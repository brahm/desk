# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""Writes the sample document that the clips of the manual of Desk Writer
open: a short newsletter of a bakery, in English or in Brazilian
Portuguese, as a plain OpenDocument text with a title, headings and body
text, so that the clips show a document people would write."""

import sys
import zipfile
from xml.sax.saxutils import escape

TEXTS = {
    "en": {
        "title": "Corner Bakery",
        "subtitle": "Autumn newsletter",
        "sections": [
            (
                "Our autumn menu",
                [
                    "As the days grow shorter, the ovens stay on a little longer. This autumn we bake "
                    "pumpkin bread, apple pies and a dark rye loaf with seeds from the farm down the road.",
                    "Every loaf is shaped by hand and baked before sunrise, so the bread you take home "
                    "in the morning was still in the oven when you woke up.",
                ],
            ),
            (
                "Opening hours",
                [
                    "We open from Tuesday to Saturday, from seven in the morning to six in the evening. "
                    "On Saturday the first batch of croissants comes out at half past seven.",
                ],
            ),
            (
                "Baking classes",
                [
                    "Twice a month we teach a small class on sourdough. Bring an apron and your "
                    "questions; we bring the flour, the starter and the coffee.",
                ],
            ),
        ],
    },
    "pt": {
        "title": "Padaria da Esquina",
        "subtitle": "Boletim de outono",
        "sections": [
            (
                "Nosso cardápio de outono",
                [
                    "Com os dias mais curtos, os fornos ficam acesos um pouco mais. Neste outono fazemos "
                    "pão de abóbora, tortas de maçã e um pão de centeio escuro com sementes do sítio vizinho.",
                    "Cada pão é modelado à mão e assado antes do sol nascer, então o pão que você leva "
                    "de manhã ainda estava no forno quando você acordou.",
                ],
            ),
            (
                "Horário de funcionamento",
                [
                    "Abrimos de terça a sábado, das sete da manhã às seis da tarde. "
                    "No sábado a primeira fornada de croissants sai às sete e meia.",
                ],
            ),
            (
                "Aulas de panificação",
                [
                    "Duas vezes por mês damos uma aula pequena de fermentação natural. Traga um avental e "
                    "as suas perguntas; nós levamos a farinha, o fermento e o café.",
                ],
            ),
        ],
    },
}

# The names of the styles as the style lists show them.
STYLE_NAMES = {
    "en": {"body": "Body", "title": "Title", "subtitle": "Subtitle", "heading1": "Heading 1", "heading2": "Heading 2"},
    "pt": {"body": "Corpo", "title": "Título", "subtitle": "Subtítulo", "heading1": "Título 1", "heading2": "Título 2"},
}

NS = (
    'xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" '
    'xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" '
    'xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" '
    'xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" '
    'office:version="1.3"'
)

STYLES = f"""<?xml version="1.0" encoding="UTF-8"?>
<office:document-styles {NS}><office:styles>
<style:default-style style:family="paragraph"><style:text-properties style:font-name="Inter" fo:font-family="Inter" fo:font-size="11pt" fo:language="{{lang}}" fo:country="{{country}}"/></style:default-style>
<style:style style:name="Standard" style:family="paragraph"/>
<style:style style:name="Body" style:display-name="{{body}}" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-bottom="8pt" fo:line-height="130%"/><style:text-properties fo:font-family="Liberation Serif" fo:font-size="12pt"/></style:style>
<style:style style:name="Title" style:display-name="{{title}}" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-bottom="2pt"/><style:text-properties fo:font-family="Inter Display" fo:font-size="30pt" fo:font-weight="bold" fo:color="#1c71d8"/></style:style>
<style:style style:name="Subtitle" style:display-name="{{subtitle}}" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-bottom="18pt"/><style:text-properties fo:font-size="14pt" fo:color="#5e5c64"/></style:style>
<style:style style:name="Heading_20_1" style:display-name="{{heading1}}" style:family="paragraph" style:parent-style-name="Standard" style:default-outline-level="1"><style:paragraph-properties fo:margin-top="14pt" fo:margin-bottom="6pt" fo:keep-with-next="always"/><style:text-properties fo:font-size="16pt" fo:font-weight="bold"/></style:style>
<style:style style:name="Heading_20_2" style:display-name="{{heading2}}" style:family="paragraph" style:parent-style-name="Standard" style:default-outline-level="2"><style:paragraph-properties fo:margin-top="10pt" fo:margin-bottom="4pt" fo:keep-with-next="always"/><style:text-properties fo:font-size="13pt" fo:font-weight="bold" fo:color="#1c71d8"/></style:style>
</office:styles></office:document-styles>
"""

MANIFEST = """<?xml version="1.0" encoding="UTF-8"?>
<manifest:manifest xmlns:manifest="urn:oasis:names:tc:opendocument:xmlns:manifest:1.0" manifest:version="1.3"><manifest:file-entry manifest:full-path="/" manifest:media-type="application/vnd.oasis.opendocument.text"/><manifest:file-entry manifest:full-path="content.xml" manifest:media-type="text/xml"/><manifest:file-entry manifest:full-path="styles.xml" manifest:media-type="text/xml"/></manifest:manifest>
"""


def content(lang):
    """The content.xml of the sample in a language."""
    texts = TEXTS[lang]
    body = [
        f'<text:p text:style-name="Title">{escape(texts["title"])}</text:p>',
        f'<text:p text:style-name="Subtitle">{escape(texts["subtitle"])}</text:p>',
    ]
    for heading, paragraphs in texts["sections"]:
        body.append(
            f'<text:h text:style-name="Heading_20_1" text:outline-level="1">{escape(heading)}</text:h>'
        )
        body += [f'<text:p text:style-name="Body">{escape(p)}</text:p>' for p in paragraphs]
    return (
        f'<?xml version="1.0" encoding="UTF-8"?>\n<office:document-content {NS}>'
        f'<office:body><office:text>{"".join(body)}</office:text></office:body></office:document-content>\n'
    )


def text_of(lang):
    """The text of the sample as the screen reader reads it, a paragraph
    to a line."""
    texts = TEXTS[lang]
    lines = [texts["title"], texts["subtitle"]]
    for heading, paragraphs in texts["sections"]:
        lines += [heading, *paragraphs]
    return "\n".join(lines) + "\n"


def write(path, lang):
    """Writes the sample of a language to path."""
    language, country = ("pt", "BR") if lang == "pt" else ("en", "US")
    with zipfile.ZipFile(path, "w") as package:
        package.writestr(zipfile.ZipInfo("mimetype"), "application/vnd.oasis.opendocument.text")
        package.writestr("content.xml", content(lang), zipfile.ZIP_DEFLATED)
        package.writestr(
            "styles.xml",
            STYLES.format(lang=language, country=country, **STYLE_NAMES[lang]),
            zipfile.ZIP_DEFLATED,
        )
        package.writestr("META-INF/manifest.xml", MANIFEST, zipfile.ZIP_DEFLATED)


if __name__ == "__main__":
    write(sys.argv[1], sys.argv[2] if len(sys.argv) > 2 else "en")
