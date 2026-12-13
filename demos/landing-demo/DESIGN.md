---
name: Lumina
description: A production desk with a field notebook for product work.
colors:
  paper: "#ffffff"
  ink: "#17212d"
  muted: "#536172"
  line: "#dce2e9"
  accent: "#254ddb"
  accent-hover: "#1839b2"
  wash: "#f3f6fc"
  note-paper: "#f6f5ee"
  note-ink: "#343c2e"
  olive: "#4d6038"
  olive-hover: "#37472a"
  field-border: "#929eae"
  note-placeholder: "#65705a"
  error: "#a32923"
typography:
  display:
    fontFamily: "Manrope, sans-serif"
    fontSize: "clamp(3rem, 6.6vw, 5.75rem)"
    fontWeight: 650
    lineHeight: 1.06
    letterSpacing: "-0.04em"
  headline:
    fontFamily: "Manrope, sans-serif"
    fontSize: "clamp(2rem, 3.5vw, 3rem)"
    fontWeight: 600
    lineHeight: 1.2
    letterSpacing: "-0.03em"
  title:
    fontFamily: "Manrope, sans-serif"
    fontSize: "1rem"
    fontWeight: 750
    lineHeight: 1.6
    letterSpacing: "-0.015em"
  plan-title:
    fontFamily: "Manrope, sans-serif"
    fontSize: "1.375rem"
    fontWeight: 600
    lineHeight: 1.45
    letterSpacing: "-0.02em"
  body:
    fontFamily: "Manrope, sans-serif"
    fontSize: "1rem"
    fontWeight: 400
    lineHeight: 1.6
  label:
    fontFamily: "Manrope, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 700
    lineHeight: 1.6
  small:
    fontFamily: "Manrope, sans-serif"
    fontSize: "0.8125rem"
    fontWeight: 400
    lineHeight: 1.6
rounded:
  control: "4px"
  surface: "0px"
spacing:
  xs: "8px"
  sm: "12px"
  md: "16px"
  mobile-pane: "20px"
  lg: "24px"
  xl: "32px"
  section-gap: "48px"
components:
  button-primary:
    backgroundColor: "{colors.accent}"
    textColor: "{colors.paper}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    padding: "12px 18px"
    width: "100%"
  button-primary-hover:
    backgroundColor: "{colors.accent-hover}"
  button-primary-notebook:
    backgroundColor: "{colors.olive}"
    textColor: "{colors.paper}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    padding: "12px 18px"
    width: "100%"
  button-primary-notebook-hover:
    backgroundColor: "{colors.olive-hover}"
  button-copy:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    padding: "10px 16px"
  mode-selected:
    backgroundColor: "{colors.ink}"
    textColor: "{colors.paper}"
    typography: "{typography.label}"
    rounded: "{rounded.control}"
    padding: "10px 16px"
  mode-selected-notebook:
    backgroundColor: "{colors.olive}"
    textColor: "{colors.paper}"
  field:
    backgroundColor: "{colors.paper}"
    textColor: "{colors.ink}"
    rounded: "{rounded.control}"
    padding: "14px 16px"
  notebook-field:
    backgroundColor: "transparent"
    textColor: "{colors.ink}"
    rounded: "{rounded.surface}"
    padding: "4px 0 12px"
  notebook-pane:
    backgroundColor: "{colors.note-paper}"
    textColor: "{colors.note-ink}"
    rounded: "{rounded.surface}"
    padding: "30px 32px"
---

# Design System: Lumina

## Overview

**Creative North Star: "Production desk, field notebook."**

The main surface is a working desk: white, ink, cobalt, clear rules and useful controls. Planning, design and exploration use a quieter field notebook with paper, olive annotations and open writing space. The notebook is a task mode inside the desk, not a site-wide theme. Both retain the same Manrope typography and reading order.

This records the finished `index.html`, `style.css` and `main.js`. The paired directions were explicitly selected by the user from the local, machine-authored and machine-reviewed Compose catalog; no external quality-card authority is implied. The surface brief retains selection provenance.

**Key Characteristics:**

- Flush-left type and functional, ruled working surfaces.
- Cobalt for production; olive and paper for exploration.
- One self-hosted type family, flat depth and compact controls.

## Colors

### Primary

**Cobalt** (`accent`, `accent-hover`) marks the page identity, headline emphasis, action and focus. **Olive** (`olive`, `olive-hover`) replaces the desk's action and focus accent only while the notebook is active; it also colors notebook annotations and rules.

### Secondary

**Error** identifies validation copy alongside an explicit message and invalid-field state.

### Neutral

**Paper, ink, muted, line and wash** provide the main canvas, text hierarchy, dividers and toolbar. **Note paper and note ink** belong to the notebook pane. **Field border** distinguishes editable production fields; **note placeholder** softens notebook prompts without borrowing the ordinary muted color.

**The Task-Scoped Color Rule.** Keep notebook changes within the desk: its toolbar becomes note paper and its controls use olive, while the page and shared brief stay white. Notebook input text retains ordinary ink; its headings use note ink.

## Typography

**Display and body font:** Manrope, with sans-serif fallback; the variable font is self-hosted at `fonts/manrope-variable.ttf`, with its license alongside the asset. Both modes use the same family.

The frontmatter records the implemented hierarchy: display for the hero, headline for section titles, title for pane headings, plan-title for the user's brief, body for prose and fields, label for controls, and small for help and annotations. Weight and tight heading tracking establish hierarchy without decorative italics. There is no fixed-ratio scale.

At the mobile breakpoint, the plan title becomes (1.25rem), navigation and mode labels become (0.75rem), and the hero supporting copy becomes body size. Secondary copy keeps normal tracking and sentence case. Notebook introductory copy is capped at (45ch); principle descriptions at (58ch).

**The One-Family Rule.** Change hierarchy with Manrope's size and weight; the notebook does not introduce a serif or handwriting face.

## Layout

The shared container is capped at (1248px), with (48px) side gutters. The desktop hero uses a (1.6fr / 1fr) grid with a (48px) gap. The desk uses a (1fr / 1.16fr) split: brief first, result or notebook second. Desktop panes use (30px 32px) padding, with rules between panes and rows.

At (1000px) and below, gutters become (24px) and pane padding becomes (24px). At (700px) and below, gutters become (20px), panes stack in reading order with (20px) padding, and mode buttons share the toolbar width. The hero and approach also become single-column. Nonessential hints disappear; labels, fields, actions and status remain. Notebook selection on mobile moves focus and scroll to its heading.

## Elevation & Depth

No box shadows, blur or hover lift. Tonal surfaces and (1px) rules separate toolbar, working panes, checklist rows and footer. The page header remains in document flow.

**The Ruled Surface Rule.** Use boundaries and surface tone to organize work; do not add soft elevation to this flat system.

## Shapes

Working containers are square. Controls have the small control radius; notebook writing fields are square with a bottom rule instead of an enclosing box. The identity mark is a clipped cobalt L. A small circular status mark accompanies text; it is not a general pill or icon system.

## Components

### Buttons and mode controls

The primary action fills the brief column, with a minimum height of (52px). Ordinary buttons have a minimum height of (44px). Copy uses a quiet outline; Load example uses underlined text. Hover changes background, text or border color. Mode buttons use `aria-pressed` and a filled selected state; notebook selection applies the scoped olive accent. Disabled copy controls use wait cursor and (0.6) opacity while writing to the clipboard.

All focus-visible elements have a (3px) active-accent outline with (4px) offset. The outline follows the desk's scoped accent. These state changes have no transition choreography.

### Fields and notebook

Production textareas and selects use the field-border stroke and white fill. Textareas resize vertically; selects retain their native affordance. Notebook fields use transparent fill, an olive bottom rule, visible labels and muted prompts. Two separate fields preserve observations and open questions. Notes survive mode switching for the current page session and can accompany a generated plan; reloading clears them.

### Checklist and feedback

Native checkboxes sit in ruled, minimum (72px) rows. Checked titles gain a strike-through and muted color; a textual progress count supplements checkbox state. Build switches to the result and focuses its heading. The updated plan title reveals by clipping over (260ms) with `cubic-bezier(0.16, 1, 0.3, 1)`. Reduced-motion preference disables animations and smooth scrolling. Copy reports success or a browser-selection fallback through a status message.

### Navigation

A plain, ruled header holds the wordmark and text anchors. Links underline and turn accent on hover; mobile keeps the same anchors. A keyboard-visible skip link goes directly to the workspace.

## Do's and Don'ts

### Do:

- **Do** preserve the production/notebook scope and shared typography.
- **Do** keep labels, visible focus, native controls and textual state feedback.
- **Do** use rules, alignment and tone to distinguish working regions.
- **Do** retain the self-hosted Manrope asset and its license.

### Don't:

- **Don't** restore the discarded cream/Fraunces/peach identity or pill controls.
- **Don't** add decorative gradient text, glass backdrops or soft surface shadows.
- **Don't** turn notebook planning into a global theme switch or imply notes persist beyond reload.
