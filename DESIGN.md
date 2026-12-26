---
name: "RustFlow Obsidian Design System"
description: "Synced from Google Stitch project 8880368312364659389 — obsidian-dark automation SaaS design system with electric violet, cyan pulse, and amber gold accents."
---

# RustFlow Obsidian Design System

Source: Google Stitch Project `8880368312364659389` (`RustFlow — Design System`).

## Overview

RustFlow pairs an obsidian-dark canvas (`#09090F`) and stepped slate surfaces (`#0D0D15`, `#12121C`, `#1B1B2B`, `#232336`) with electric violet (`#8B5CF6`) for primary CTAs and active workflow states, cyan (`#22D3EE`) for live data flow, selection rings, and AI telemetry, and warm amber gold (`#F5C76A`) for sticky notes, Pro/Enterprise tier badges, and milestone highlights.

## Color Tokens

| Role | Hex | Usage |
| :--- | :--- | :--- |
| `background` | `#09090F` | Infinite canvas void and outer application backdrop |
| `on-background` | `#F4F4F8` | Primary high-contrast body and headline ink |
| `surface-container-lowest` | `#0D0D15` | Left navigation rail, top bars, code & JSON panes |
| `surface` | `#12121C` | Primary cards, workflow nodes, panels |
| `surface-container-low` | `#161623` | Table headers, secondary card wells |
| `surface-container` | `#1B1B2B` | Buttons, inputs, chip containers |
| `surface-container-high` | `#232336` | Hover containers and raised interactive controls |
| `surface-container-highest` | `#2C2C42` | Active selected containers |
| `on-surface-variant` | `#A8A8C0` | Muted copy, helper labels, table metadata |
| `outline` | `#5E5E7A` | Emphasized outlines |
| `outline-variant` | `#2A2A3E` | Crisp 1px borders separating tonal layers |
| `primary` | `#8B5CF6` | Primary CTAs, active tabs, trigger borders |
| `primary-deep` | `#6D28D9` | Primary hover states |
| `primary-container` | `#2E1E5C` | Active nav rail item & badge fills (`on`: `#E9DDFF`) |
| `secondary` | `#22D3EE` | Selected node rings, AI telemetry, animated wires |
| `secondary-container` | `#0B323D` | Running badges & test buttons (`on`: `#A5F3FC`) |
| `accent` | `#F5C76A` | Tier badges, sticky notes, nurture branches |
| `accent-container` | `#3B2D10` | Sticky note & PRO pill fill (`on`: `#FDE6B1`) |
| `success` | `#34D399` | Completed executions (`container`: `#0D3326`, `on`: `#A7F3D0`) |
| `warning` | `#FBBF24` | Approval wait & caution badges (`container`: `#291D00`) |
| `error` | `#FB7185` | Failed runs & revoke actions (`container`: `#3D121E`, `on`: `#FECDD3`) |

## Typography & Iconography

- **Display & Headings**: `Space Grotesk` (`600`, `700`), negative tracking (`-0.2px` to `-1.2px`).
- **UI Labels & Body**: `Inter` (`400`, `500`, `600`), clean hierarchy, `tabular-nums` on telemetry, quotas, latencies, and prices.
- **Code, IDs & Payloads**: `Space Mono` (`400`).
- **Icons**: `Material Symbols Outlined`.

## Layout, Shape & Motion

- **Spatial Grid**: `4px`/`8px` steps; `240px` fixed desktop navigation rail; `1280px` centered marketing sections; edge-to-edge 3-pane Workflow Editor (`256px` Node Library | `24px` dotted canvas | `320px–384px` Inspector Drawer).
- **Radii**: `6px` (`sm`), `8px` (default inputs/buttons), `12px` (`md` cards/nodes), `16px` (`lg` feature panels), `9999px` (`full` pills).
- **Motion**: `120ms cubic-bezier(0.2, 0, 0, 1)` hover/state transitions; `220ms` drawer enters; `edgeFlow` linear dash animation on active SVG bezier connections; respects `prefers-reduced-motion`.
