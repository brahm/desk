# Packages of ODF

- `plain.odt`: a short text with two headings, a note, a list, a table
  with a merged cell and a link, written by hand.
- `libreoffice-aes-cbc.odt`: `plain.odt` saved by LibreOffice 24.2 with
  the password `desk`, each stream on its own in AES-256 CBC with a key
  from PBKDF2, as ODF 1.3 has it.
- `libreoffice-aes-gcm.odt`: the same, saved with the experimental
  features of LibreOffice 24.2 on, which encrypt the whole package in
  one stream in AES-256 GCM with a key from Argon2id, as ODF 1.4 has it.

`make-encrypted.py` saves them again through the UNO bridge of
LibreOffice: `python3 make-encrypted.py save plain.odt out.odt desk`.
The tests of `desk-odf` open them (W026, DOC-08).
