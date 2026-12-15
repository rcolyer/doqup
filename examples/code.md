# Filling a template in one pass

doqup builds every page from one HTML template with placeholders such as
`{{TITLE}}` and `{{CONTENT}}`. The obvious approach, a `replace` call per key,
has a subtle bug: if the document itself contains the text `{{TITLE}}`, a later
replacement rewrites it. This function from `src/serve.rs` avoids that by
walking the template **once**:

```rust
fn fill(template: &str, value: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{{") {
        let Some(len) = rest[start + 2..].find("}}") else { break };
        let key = &rest[start + 2..start + 2 + len];
        out.push_str(&rest[..start]);
        match value(key) {
            Some(v) => out.push_str(&v),
            None => out.push_str(&rest[start..start + len + 4]),
        }
        rest = &rest[start + len + 4..];
    }
    out.push_str(rest);
    out
}
```

## How it works

1. **Find** the next `{{`, then the `}}` that closes it. The name between them
   is the key.
2. **Copy** the text before the placeholder as it is.
3. **Ask** the `value` closure for the key. A known key is replaced; an unknown
   one is copied unchanged.
4. **Move on** past the placeholder. Inserted text is never scanned again, so
   a value can contain `{{…}}` safely.

Each byte of the template is looked at a constant number of times, so filling
takes $O(n)$ time for a template of $n$ bytes.

## Proving it with a test

```rust
#[test]
fn fill_replaces_known_keys_once() {
    let out = fill("a {{X}} b {{Y}} {{X}}", |k| (k == "X").then(|| "{{Y}}".to_string()));
    assert_eq!(out, "a {{Y}} b {{Y}} {{Y}}");
}
```

> [!NOTE]
> The inserted `{{Y}}` survives untouched, while the template's own `{{Y}}`,
> an unknown key, is left as written.
