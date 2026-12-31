# Adding a language

Each language is one file in this folder. The UI reads strings through
`Strings`, so adding a language does not require touching UI code.

1. Copy `en_us.rs` to `<locale>.rs` (for example `ja_jp.rs`) and translate the
   values. Keep every `{}` placeholder in templates and keep the same number of
   placeholders in the same order. For a partial translation you can add
   `..EN_US` at the end of `STRINGS` to fall back to English for omitted fields.
2. Add a 24x16 raw RGBA flag at `assets/flags/<locale>.rgba` and point the
   copied `flag()` function at it.
3. In `mod.rs`, add `mod <locale>;`, re-export its `STRINGS`, and add one entry
   to the `languages!` list with its locale code, native name, geocoder code,
   RTL boolean (`true` for right-to-left scripts such as Arabic), and module
   name.
4. Run `cargo test i18n` and `cargo test --bin Tobira --offline`.

The locale code, native name, and geocoder code all live in that single
`languages!` entry; the language picker builds itself from `AppLang::ALL`.
