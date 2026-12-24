---
title: Getting started
description: Open files, switch views, render Mermaid diagrams, and change themes in ZMark.
---

## Open your files

- Drag `.md` files, folders, or local images into the window, or press `Cmd+O` / `Ctrl+O`.
- The sidebar holds folder roots, external files, and unsaved drafts. Use **Files** to filter by name and **Outline** to jump between headings.
- Select several items with Shift, Cmd, or Ctrl to hide or move them to the Trash in one step. Hidden items can be restored within 5 seconds.

## Source, Split, Preview

Switch with `Cmd+1` / `Cmd+2` / `Cmd+3` (`Ctrl` on Windows and Linux). In Split mode the editor and the preview scroll together, aligned by block. The active view mode, sidebar state and tab, folder expansion states, and split ratio are restored across restarts.

GFM and standard HTML `<table>` blocks (including `<thead>`, `<tbody>`, `<tfoot>`, `colspan`, and `rowspan`) render natively in the preview.

Auto-save runs when the editor is idle or the window loses focus, for files that already have a path. A new draft asks for a location on the first manual save.

## Find text

Press `Cmd+F` / `Ctrl+F` to search the source or rendered preview. In Split mode, click the pane you want to search first. Preview search matches visible text across Markdown formatting, so `today is sunny` also finds `today is **sunny**` in the source.

## Mermaid diagrams

Write a flowchart, sequence diagram, or radial mind map in a fenced `mermaid` code block. ZMark renders it locally to SVG. Click a diagram or a local image to zoom and pan in the lightbox.

By default diagrams use Mermaid's own colors (and respect `%%{init}%%` directives). Turn off **Use default Mermaid colors** in **Settings → Theme** to match diagrams to your palette.

## Images

Local PNG, JPEG, GIF, WebP, and SVG files display relative to the document or by absolute path. Remote `http(s)` images are not fetched.

## Themes and fonts

- **Theme** lets you choose Light, Dark, or System mode, edit a custom theme, pick one of 8 palettes, and set the text selection highlight.
- **Display & Fonts** controls body and code fonts, font size, interface zoom, and reading mode (Standard, Newsprint, Book, or Compact).
- **Editor & Save** lets you set the preview column to full width and show line numbers in both the source editor and preview code blocks.

## Export

`Cmd+Shift+E` / `Ctrl+Shift+E` exports a standalone HTML file. Image paths stay as references and Mermaid blocks stay as fenced code.
