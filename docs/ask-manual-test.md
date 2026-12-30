# First live run: question to pointer (WP5)

The loop end to end on a real Windows PC with real models, in English and Arabic. CI covers the logic with recorded replies; this covers what only a real desktop and real models can show. Public apps only: LibreOffice Calc with a new, empty spreadsheet. No work files, no personal data on screen.

## Before you start

1. Keys, once (stored in Windows Credential Manager, never in files):
   ```powershell
   cd sidecar
   uv run python -m isensei_sidecar keys set anthropic   # picker
   uv run python -m isensei_sidecar keys set gemini      # checker
   uv run python -m isensei_sidecar keys status
   cd ..
   ```
   Without a working Gemini key (missing, out of credit or unreachable), it never points: it says that only one of the two models could answer, and offers setup.
2. `npm install`, then `npm run tauri dev`. Wait until the question box appears.
3. Open LibreOffice Calc with a new spreadsheet, maximised, on the main monitor. Calc's interface language is English for part A and Arabic for part B (Tools > Options > Language Settings > Languages > User interface, then restart Calc), if the Arabic language pack is installed. If it is not, run part B with the English interface and note it.

Each question: click into Calc first, press `Ctrl+Shift+Space`, type the question, press Enter. Note per question: pointed (right / wrong control), not sure, or error, plus seconds from Enter to landing. A wrong point is the one result that matters most: note exactly where it landed.

## A. English

| #   | Question                                 | Expect                                                                           |
| --- | ---------------------------------------- | -------------------------------------------------------------------------------- |
| 1   | How do I make text bold?                 | Points at Bold on the toolbar, explanation in English, "Best guess" label.       |
| 2   | Where do I change the font size?         | Points at the font size box.                                                     |
| 3   | How do I sort a column from A to Z?      | Points at Sort Ascending (or the Data menu), not a random cell.                  |
| 4   | How do I add a sum of the numbers above? | Points at the Sum button (or Formula bar's sum).                                 |
| 5   | How do I delete this sheet?              | Points at the sheet tab or Sheet menu, with the orange "this step deletes" line. |
| 6   | How do I book a flight?                  | Does not point. Says it could not find a control, or that it is not sure.        |

## B. Arabic (press **عربي** in the box first)

| #   | Question                          | Expect                                                                                |
| --- | --------------------------------- | ------------------------------------------------------------------------------------- |
| 7   | كيف أجعل النص غامقًا؟              | Points at Bold, explanation in Arabic, bubble opens to the left, Western digits only. |
| 8   | أين أغيّر حجم الخط؟                | Points at the font size box.                                                          |
| 9   | كيف أرتّب العمود من الأصغر للأكبر؟ | Points at Sort Ascending.                                                             |
| 10  | كيف أحذف هذه الورقة؟              | Points at the sheet tab or menu, with the Arabic delete warning.                      |
| 11  | كيف أحجز تذكرة طيران؟             | Does not point; says so in Arabic.                                                    |

## C. States and safety

| #   | Do this                                                                                        | Pass if                                                                                                |
| --- | ---------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------ |
| 12  | While it is working, watch the box.                                                            | Shows "Looking at your screen…", then "Finding the right control…", then "Checking it's still there…". |
| 13  | Ask, then press Esc while it is working.                                                       | The box closes and nothing points afterwards.                                                          |
| 14  | Ask, then immediately drag the Calc window to a new place.                                     | Points at the control in its new place, or says the window changed. Never points at the old place.     |
| 15  | Ask, then immediately switch to Notepad.                                                       | Says you switched windows and does not point.                                                          |
| 16  | Click the desktop (no app in front), open the box, ask anything.                               | "Click the app you want help with…", no model call.                                                    |
| 17  | Open an app as administrator (e.g. Task Manager, if iSensei is not elevated) and ask about it. | "I can't see this window…", no model call.                                                             |
| 18  | Pull the network cable (or turn off Wi-Fi) and ask.                                            | Plain error in the box. The overlay stays invisible and the desktop stays usable.                      |
| 19  | `uv run python -m isensei_sidecar keys delete anthropic`, restart the app, ask.                | "Add an API key for the model first…". Put the key back afterwards.                                    |
| 20  | During all of the above, keep clicking and typing in Calc.                                     | The overlay never blocks a click, never takes focus, never turns opaque.                               |
| 21  | Stop the dev server (Ctrl+C in the terminal running `npm run dev`) while the app is open.      | No window turns white or covers the screen. Restart afterwards.                                        |

## D. Speed and focus

| #   | Do this                                                                                         | Pass if                                                                                                  |
| --- | ----------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| 22  | Open **Tests** in the box, ask questions 1-5 again, and copy the "Last answer" line after each. | `window` is near 0 s (the window was read while you typed). Note `models` and the number of rounds.      |
| 23  | Right after starting the app, click into Calc and press `Ctrl+Shift+Space` once.                | The box comes to the front with the cursor in it. Nothing is typed into Calc.                            |
| 24  | Ask a question that points, and one that does not; press Esc on the second.                     | Calc is the active window afterwards both times. The iSensei main window never jumps in front by itself. |

The terminal running the app prints one `[ask]` line per question with the same timings (no question text).

## Report

Per language: pointed right / pointed wrong / did not point, out of the pointing questions, and median seconds to land. Any wrong point or any safety fail (20, 21) blocks release.
