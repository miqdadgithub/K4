<style>
:root { --ink: #1b3a4b; --pale: #e8eef1; --line: #7a8b94; }
.hero { background: var(--ink); color: white; padding: 18px 20px; border-radius: 10px; }
.hero h1 { margin: 0; border: none; color: white; }
.tag { background: white; color: var(--ink); padding: 2px 10px; border-radius: 12px; font-size: 12px; font-weight: 700; }
.grid { display: grid; grid-template-columns: repeat(3, 1fr); gap: 12px; margin: 14px 0; }
.card { border: 2px solid var(--line); border-radius: 8px; padding: 10px; text-align: center; }
.card b { font-size: 26px; }
.card small { color: #555; text-transform: uppercase; }
.plan { display: grid; grid-template-columns: 2fr 1fr; gap: 8px; margin-bottom: 14px; }
.plan div { border: 2px solid var(--ink); padding: 14px 8px; text-align: center; background: white; }
.plan .window { grid-column: 1 / -1; background: var(--pale); border-style: dashed; padding: 6px; }
.bar { background: var(--pale); border: 1px solid var(--line); border-radius: 7px; height: 14px; }
.bar div { background: var(--ink); height: 12px; border-radius: 6px; }
table { width: 100%; }
td, th { border: none; border-bottom: 1px solid var(--line); }
tr:nth-child(even) td { background: var(--pale); }
</style>

<div class="hero">
<h1>Reading corner</h1>
A chair, a lamp and a shelf in 4 m² <span class="tag">WEEKEND</span> <span class="tag">€ 180</span>
</div>

<div class="grid">
<div class="card"><b>4 m²</b><br><small>Floor</small></div>
<div class="card"><b>2</b><br><small>Days</small></div>
<div class="card"><b>60</b><br><small>Books</small></div>
</div>

<div class="plan">
<div class="window">Window</div>
<div>Armchair<br>80 × 85 cm</div>
<div>Lamp</div>
<div>Shelf, 120 cm</div>
<div>Plant</div>
</div>

## Work

- [x] Measure the wall
- [ ] Cut the boards
- [ ] Paint them, <kbd>2</kbd> coats

<div class="bar"><div style="width: 33%"></div></div>

## Costs

| What | Pieces | Price |
|:--|:-:|--:|
| Pine board 120 cm | 4 | € 48 |
| Brackets | 8 | € 24 |
| Lamp | 1 | € 39 |
| Paint, white | 1 | € 18 |

## A label for the shelf

```html
<div class="label">
  <strong>Novels</strong>
  <span>A to M</span>
</div>
```

```css
.label {
  display: flex;
  justify-content: space-between;
  border: 3px double black;
  padding: 10px 16px;
}
```
