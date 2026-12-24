set shell := ["cmd.exe", "/c"]

coverage:
    cargo tarpaulin --out Html
