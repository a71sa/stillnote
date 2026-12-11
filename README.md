# Still Notes

Still is a native Windows scratchpad for quick notes, Markdown files, and visual canvases. It runs as one Rust process with a native editor and keeps its library on your computer.

## Run

Copy the built `target/release/still.exe` to a folder of your choice and double-click it. The current release is for x64 Windows. If Windows reports a missing `VCRUNTIME140.dll`, install the [Microsoft Visual C++ Redistributable for x64](https://learn.microsoft.com/en-us/cpp/windows/latest-supported-vc-redist/).

To build from source, install the Rust MSVC toolchain and C++ build tools, then run these commands.

~~~powershell
cargo build --release --locked
.\target\release\still.exe
~~~

You can pass a Markdown or text file path to the executable. The app opens that file in the running window if Still is already open.

## December 8, 2026 release

- Open or drop legacy Windows text files alongside UTF-8 and UTF-16 files. Linked files retain their detected encoding and line endings when saved. **Save file as** writes a UTF-8 copy of a legacy file.
- Plain-text previews preserve line breaks, blank lines, and literal characters. **More options → Show line numbers** adds a small gutter in the editor and remembers your choice.
- **More options → New password-protected note** creates a note whose body is encrypted before it reaches the library file. **Save and lock** closes the editor, and **Unlock note** reopens it with the password.
- Find and Replace works in the active editable note, including linked `.txt` files. Use **Match case** or **Whole words** to narrow matches, and undo **Replace all** in one step.

## Update and back up

Still loads notes, groups, and settings from `library.json` in `%LOCALAPPDATA%\Still Notes` and keeps canvas images in the `images` subfolder. Moving or replacing `still.exe` under the same Windows account keeps the same library. If you launch with `STILL_DATA_DIR`, keep using that setting to open the same library.

1. To locate your library, open **More options → Open notes folder**.
2. Right-click the Still tray icon and choose **Exit Still**. For a backup, copy the entire notes folder after exiting. Keep a separate copy of any linked files you want to back up, since they live at their original paths.
3. To update, replace `still.exe` with the newer build and open it again.

To move to another PC, copy the library folder as well as the executable. Keep linked files at paths the app can reach, or open them again from their new locations. Private captures use Windows DPAPI and typically require the original Windows account and PC to decrypt. [Microsoft DPAPI documentation](https://learn.microsoft.com/en-us/windows/desktop/api/dpapi/nf-dpapi-cryptprotectdata)

Password-protected notes travel with the library backup and require their original password. Their public titles are stored with the library metadata. While preparing an update, a separate output directory is available with `cargo build --release --locked --target-dir target/fresh-release` if Windows is still holding the original executable open.

## Use Still

| Shortcut | Action |
| --- | --- |
| Ctrl+Alt+Space | Open the quick capture box, even from another app |
| Ctrl+Alt+F9 | Open the main Still Notes window while Still is running |
| Ctrl+N / Ctrl+Shift+N | Create a note / canvas |
| Ctrl+K | Search titles, note contents, and canvas cards |
| Ctrl+F / Ctrl+H | Find or replace text in the active note |
| F3 / Shift+F3 | Find the next or previous match in the active note |
| Ctrl+O | Open a Markdown or text file |
| Ctrl+S | Save to the library, or write to the linked file |
| Ctrl+Shift+S | Save a note as a Markdown or text file |
| Ctrl+P | Switch between Markdown source and preview |
| Ctrl+B / Ctrl+I | Toggle Markdown bold / italic |
| Ctrl+Shift+F | Format the open JSON or XML file |
| Ctrl+Shift+G | Open the library overview |

- **Notes.** Start typing immediately and leave the title blank to use the first line as the name. The Windows editor supports Unicode, bidirectional text, and system input methods.
- **Formatting.** Select text and use **Bold** or **Italic**. Still inserts Markdown markers and renders the style in **Preview**.
- **Line numbers.** Choose **More options → Show line numbers** in the text editor. Still remembers the setting. Wrapped text keeps its original line number.
- **Find and replace.** Use **Ctrl+F**, **Ctrl+H**, or the commands under **More options** to open the dialog for the active note. **Find next** and **Previous** wrap at the ends of the note. **Replace** updates the selected match, and **Replace all** updates every match in the current note. Use **Ctrl+Z** to undo the entire **Replace all** operation, and **Ctrl+S** to write edits back to a linked file. Use **Ctrl+K** to search the whole library.
- **Text direction.** Paragraphs follow the first strong character by default. Choose **Direction** in a note, or right-click a text card, to set left-to-right or right-to-left for that document or card. Use Ctrl+Shift+A, Ctrl+Shift+L, or Ctrl+Shift+R to switch from the keyboard.
- **Appearance.** Choose **System**, **Light**, **Dark**, **Graphite**, **Nord**, **Dracula**, or **Solarized Light** under **More options**. Still remembers your choice. In a narrow window, use **Library** to switch between the sidebar and the workspace.
- **Library.** Drag the divider to resize the sidebar, or use its top-right button to hide it. **Overview** displays note excerpts, canvas tiles, and available image thumbnails. Library search also filters the grid.
- **Organize.** Open **All items** above the sidebar list to create or switch groups. With a group selected, use that menu to rename it, give it a color or icon, or delete the group and move its items to **Ungrouped**. Right-click a note or canvas in the sidebar or **Overview** to move, rename, color, or delete it. Items without a custom color use their group’s color.
- **Quick capture.** Press **Ctrl+Alt+Space** from another app, or use **Ctrl+Shift+Space** inside Still. Enter saves the line to **Inbox**. Use **Open Inbox** in the tray menu or choose **Inbox** from the sidebar group menu. Toggle **Private off** to **Private on** before entering a password or other secret. Windows encrypts private captures on this PC, and **Reveal private capture** opens their text for viewing and copying.
- **Password-protected notes.** Choose **More options → New password-protected note**, set a password, and enter the note. **Save and lock** encrypts the body in the library. Select the note and choose **Unlock note** to read or edit it. Search can find the note by its public title. Its body stays out of search and previews. Keep the password to reopen the note or restore it from a backup.
- **Desktop widget.** Choose **Show desktop widget** from the tray or **More options**. The floating panel stays above other windows and lets you open Quick Capture, Inbox, or the main app. Drag the Still Notes header to move it. Close it with the **×** button.
- **JSON and XML.** Open or drop structured files to see color-coded syntax. **Format JSON** and **Format XML** indent valid documents. Formatting modifies the draft and supports undo. JSON formatting preserves key order and value spelling. XML formatting preserves mixed content and sections marked with xml:space="preserve".
- **Files.** Open or drop plain text, Markdown, logs, CSV/TSV, and common configuration files such as INI, YAML, and TOML. Drop a text file onto a canvas to add a linked note card. Still autosaves your draft to the library. **Save** writes back to the linked file using its detected encoding and line-ending style. Still reads UTF-8, UTF-16 with a byte-order mark, recognizable UTF-16 without one, and legacy text in the active Windows code page. **More options → Save file as** writes a UTF-8 copy of a legacy file, including characters the original encoding cannot store.
- **Canvases.** Add text cards or images, drop image files, or press Ctrl+V to paste a clipboard image. Double-click a text card to edit it. Drag cards to move them and use the selected card’s lower-right corner to resize it. Scroll over a long text card to read more, or right-drag to pan the canvas. Ctrl+wheel zooms around the pointer. Open the zoom percentage menu to **Fit canvas**, choose a preset, or reset the view.
- **Linked notes.** Choose **Link note** on a canvas and pick a note from the library, or drop a Markdown file onto the board. The card renders Markdown by default. Scroll over the card to read more, resize it for more room, or double-click for a larger preview. Use **Close preview** or Esc to return to the board. Right-click the card and choose **Edit linked note** to edit the original.
- **Preview.** Plain-text files show their original line breaks and spacing. Markdown preview preserves line breaks and renders headings, emphasis, quotes, lists, task lists, and code blocks. Tables have a simple text layout, and images appear as alt text. Mermaid blocks appear as editable diagram source.
- **Tray.** Closing the window keeps Still available for quick capture. Reopen it from the Windows notification area or choose **Exit Still** from the tray menu to stop it.
