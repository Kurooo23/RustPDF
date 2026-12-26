# Component Specifications: Adobe Acrobat Modern UI Clone

## C01: TopNavBar
- Height: 42px
- Background: `#1e1e1e`
- Components:
  - Hamburger `≡ Menu` dropdown (Berkas, Edit, Tampilan, Bantuan)
  - Home button `⌂`
  - Document Tab Bar: Active tab pill (`#2b2b2b`) with file title and close `✕` button, `+ Create` tab
  - Quick Search Box: `Find text, tools, or help 🔍` (integrated with live in-page highlight)
  - Quick Actions: Undo `⟲`, Redo `⟳`, Save `💾`, Print `🖨`, Share `↗`

## C02: SubNavBar (Mode Bar)
- Height: 38px
- Background: `#191919`, bottom border `#2e2e2e`
- Tabs:
  - `All tools` (Toggles left Tools drawer)
  - `Read` (Clean reading mode, minimizes sidebars)
  - `Edit` (Activates annotation & text toolbars)
  - `Convert` (Direct batch format converter)
  - `E-Sign` (Digital signatures)

## C03: AllToolsDrawer (Left Sidebar)
- Width: 230px
- Background: `#252525`
- Header: `All tools` with close `✕` button
- Items with Color-coded Badges:
  - 📤 Export a PDF (Cyan badge)
  - ✏️ Edit a PDF (Pink badge)
  - 📄 Create a PDF (Salmon badge)
  - 📑 Combine files (Blue badge)
  - 🗂️ Organize pages (Green badge)
  - ✨ Generative summary (Extract text / stats)
  - ✍️ Request e-signatures (Purple badge)
  - 🔍 Scan & OCR (Text layer)
  - 🛡️ Protect a PDF (AES password encrypt)
  - ⬛ Redact a PDF (Blackout sensitive text)
  - 🗜️ Compress a PDF (Stream optimizer)
  - 📋 Prepare a form (Form fields)
- Bottom Banner: "Convert, edit and e-sign PDF forms & agreements" with Pro Free button

## C04: FloatingQuickActionDock (Vertical Tool Pill)
- Anchored: Left of the document paper canvas
- Width: 42px, Radius: 20px, Shadow: 4px blur `#00000080`
- Background: `#2c2c2c`
- Buttons:
  - ↖ Select / Pointer (Blue `#0d6efd` when active)
  - 🖊 Highlighter (Luminous yellow ink)
  - ✏ Draw / Pen (Smooth vector ink)
  - 💬 Sticky Note / Comment
  - 🔤 Add text (In-place text note)
  - 🖋 Sign (Signature stamp)
  - ⌫ Eraser (Stroke hit-test eraser)
  - 🗑 Clear all strokes

## C05: DocumentViewport (Main Canvas)
- Background: `#2b2b2b`
- Paper: Centered `#ffffff` sheet with soft drop-shadow
- Rendering: 100% vector fidelity via Chromium PDFium
- Scrolling: Smooth continuous mouse wheel scroll
- Highlighting: In-page visual search highlight (yellow for all matches, glowing orange for active match)

## C06: RightUtilityRail & HUD
- Width: 46px
- Background: `#1e1e1e`, left border `#2e2e2e`
- Vertical Action Rail:
  - ⟲ Rotate page Counter-Clockwise (90°)
  - ⟳ Rotate page Clockwise (90°)
  - 🗑️ Delete current page
  - 📑 Document Bookmarks / Metadata
  - 🖼️ Page Thumbnails drawer toggle
  - 🌓 Night / Dark Mode reading toggle (color shader invert)
- Bottom-Right HUD:
  - Page indicator: `1 / 34` with `▲` Prev and `▼` Next
  - Zoom reset: `[1:1]` (100%)
  - Fit Width / Fit Page: `[⤢]`
