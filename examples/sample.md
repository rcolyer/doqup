---
title: "doqup *feature tour*"
author:
  - Ada Lovelace
  - Alan Turing
date: 2026-12-14
---

# Overview {#overview}

This file exercises every feature of **doqup**. Toggle *GitHub Flavored* and
*Pandoc* in the toolbar to see what each dialect contributes.

## GitHub Flavored Markdown

| Feature        | Syntax              | Aligned |
|:---------------|:-------------------:|--------:|
| Tables         | pipes               |       1 |
| Strikethrough  | `~~text~~`          |      22 |
| Autolinks      | www.example.com     |     333 |

- [x] Task lists
- [ ] Unchecked item
- ~~Strikethrough~~ and emoji :tada: :rocket:

> [!NOTE]
> GitHub-style alerts are supported.

> [!WARNING]
> Careful now.

## Code

```rust
/// Syntax highlighting is done in Rust by syntect.
fn main() {
    let greeting = "Hello, doqup!";
    println!("{greeting}");
}
```

```python
def fib(n: int) -> int:
    return n if n < 2 else fib(n - 1) + fib(n - 2)
```

```{.javascript .numberLines}
// Pandoc-style attributes: the first class is the language.
const sum = [1, 2, 3].reduce((a, b) => a + b, 0);
```

## Math (MathJax)

Inline math like $e^{i\pi} + 1 = 0$ and $\sum_{k=1}^n k = \frac{n(n+1)}{2}$.

$$
\int_{-\infty}^{\infty} e^{-x^2}\,dx = \sqrt{\pi}
$$

$$
\begin{aligned}
\nabla \cdot \mathbf{E} &= \frac{\rho}{\varepsilon_0} \\
\nabla \times \mathbf{B} &= \mu_0 \mathbf{J} + \mu_0\varepsilon_0 \frac{\partial \mathbf{E}}{\partial t}
\end{aligned}
$$

```math
\det(A - \lambda I) = 0
```

## Pandoc extensions

Water is H~2~O and Einstein wrote E = mc^2^. "Smart quotes" -- and dashes --- work.

Here is a footnote[^1] and an inline one.^[Inline notes need no label.]

[^1]: Footnotes are collected at the end of the document.

Term one
: Definition lists come from Pandoc.

Term two
: With *inline* markup.

::: {.warning #careful}
A **fenced div** with attributes.
:::

This is [small caps]{.smallcaps} via a bracketed span.

+---------------+---------------+
| Grid          | Tables        |
+===============+===============+
| span two columns              |
+---------------+---------------+

| Fruit  | Price |
|--------|------:|
| Apple  | 1.20  |
| Banana | 0.50  |

Table: Prices with a Pandoc table caption.

![An implicit figure, captioned from its alt text](swatch.png)

Jump back to the [overview](#overview), or open [the README](../README.md).
