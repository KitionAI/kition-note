---
aliases:
  - Tables and math
tags:
  - reference
  - syntax
---
This note shows tables, math and diagrams.

## Tables

A table is a header row, a delimiter row, and body rows:

| Planet | Moons | Ring system |
| ------ | ----- | ----------- |
| Mercury | 0 | no |
| Earth | 1 | no |
| Saturn | 146 | yes |

The outer pipes are optional, and the columns need not line up:

First column | Second column
--- | ---
short | a longer cell
x | y

Colons in the delimiter row align a column:

| Left | Centre | Right |
|:-----|:------:|------:|
| a | b | c |
| longer text | middle | 1,024.50 |

Cells hold inline formatting: **bold**, `code`, [links](https://example.org), [[Wikilinks]], and ==highlights==. A pipe inside a cell is escaped:

| Expression | Meaning |
|---|---|
| `a \| b` | either a or b |
| [[01-basic-formatting\|Basics]] | a wikilink with a label |
| ![[diagram.png\|120]] | an embed with a width |
|  | an empty first cell |

A table with a header only:

| Name | Value |
|---|---|

## Math

Inline math sits between dollar signs: $e^{i\pi} + 1 = 0$, and $\sqrt{a^2 + b^2}$ is the length of the diagonal. A price such as $5 and $10 is not math.

A block of math stands between double dollar signs:

$$
\begin{aligned}
\nabla \cdot \mathbf{E} &= \frac{\rho}{\varepsilon_0} \\
\nabla \cdot \mathbf{B} &= 0
\end{aligned}
$$

$$\int_0^1 x^2 \, dx = \frac{1}{3}$$

A matrix:

$$
\begin{pmatrix}
1 & 0 \\
0 & 1
\end{pmatrix}
$$

## Diagrams

A Mermaid block draws a flowchart:

```mermaid
graph TD
    Start --> Check{Is it saved?}
    Check -->|Yes| Done
    Check -->|No| Save
    Save --> Done
```

And a sequence diagram:

```mermaid
sequenceDiagram
    Alice->>Bob: Is the file the same?
    Bob-->>Alice: Byte for byte.
```

Links in a diagram can point to notes:

```mermaid
graph LR
    A[Inbox] --> B[Projects]
    class A,B internal-link;
```

## HTML blocks

<div align="center">
  <img src="banner.png" alt="Banner" width="300">
</div>

<table>
  <tr><th>Raw</th><th>HTML</th></tr>
  <tr><td>stays</td><td>as written</td></tr>
</table>

Markdown inside an HTML block is not read as Markdown, so the file keeps every character as written.
