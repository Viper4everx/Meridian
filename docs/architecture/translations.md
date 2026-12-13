# Translations: how Amana speaks other languages (D101)

## In the code

Every bit of text Amana shows is written in English inside `t("...")`:

```rust
use meridian_config::words::{t, tf};

text(t("Monthly payment"))
```

Text with something filled in uses `tf` and a `{mark}`:

```rust
tf("e.g. {hint}", &[("hint", hint)])
```

`t` gives back the translation of the English for the person's language,
or the English itself when there is none. So nothing is ever blank.

Words that are the same everywhere (maths names such as `sin`, `cos`,
`AC`) are left as plain text.

## The language files

One file per language in `system/lang/`, installed to
`/usr/share/meridian/lang/`. The file name is the language code:
`de.toml`, `ja.toml`, `zh_CN.toml`, `pt_BR.toml`, `en_GB.toml`...

```toml
"Monthly payment" = "Monatliche Rate"
"e.g. {hint}" = "z. B. {hint}"
```

The English on the left must match the code exactly. The `{marks}` must
stay the same (a test checks this). A setting like `de_AT.UTF-8` uses
`de_AT.toml` if it exists, otherwise `de.toml`.

## Checking what's missing

```
cargo xtask words
```

lists, for each language, how many words are translated and which are
missing.

## Trying a language without installing

```
LANG=de_DE.UTF-8 MERIDIAN_LANG_DIR=system/lang meridian-calculator
```
