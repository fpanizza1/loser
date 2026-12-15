# Loser

A calorie and weight tracker built on Rune for Android and desktop. It's simple and quick, with nothing in the way.

**Main rule:** a normal log takes under 3 seconds and at most 3 taps. A feature that breaks this rule doesn't go in.

---

## 1. Principles

- **Use the home screen for everything.** The numbers you need sit on the home screen, and logging happens from there too. There's no tab bar and no dashboard.
- **Numbers first.** Calories left is the biggest thing on screen. Everything else is smaller.
- **No accounts, ads, streaks, badges, social features or articles.** The settings screen fits on one screen.
- **Smooth the weight.** Daily scale numbers jump around. The app shows a trend line so a single bad morning doesn't matter.
- **Offline first.** Everything works with no network. Only the AI label scan needs a connection.

### Out of scope (on purpose)
Exercise tracking, recipes, water, step counting, meal plans, photo-of-a-plate estimates, notifications that nag, and a food diary split into breakfast, lunch and dinner. A day is one list.

---

## 2. Home screen

```
┌─────────────────────────────────┐
│  Sun 14 Dec                  ⚙  │
│                                 │
│            1 240                │  ← remaining kcal, very large, rolling digits
│         kcal left               │
│    ━━━━━━━━━━━━━━━━━━━━━━━━━━   │  ← thin progress line (eaten / target)
│                                 │
│   P 92/150   C 110/200   F 38/70│  ← three slim bars, grams
│   ▬▬▬▬▬▬░░░  ▬▬▬▬▬░░░░  ▬▬▬▬░░░ │
│                                 │
│   ╭─ 82.4 kg ── ▼ 0.6 / wk ──╮  │  ← trend weight + weekly rate
│   │    ·  ·                  │  │
│   │  ──────╲___·___  ·       │  │  ← trend line, daily weigh-ins as dots
│   │          ·     ╲____     │  │
│   ╰──────────────────────────╯  │
│                                 │
│   Today                         │
│   + 420  Oats & yoghurt   08:10 │  ← swipe left to delete, tap to edit
│   + 610  Lunch            13:02 │
│   − 200  Correction       18:40 │
│                                 │
│   ┌───────┐ ┌───────┐ ┌───────┐ │
│   │  kcal │ │  scan │ │  kg   │ │  ← three thumb-reach buttons
│   └───────┘ └───────┘ └───────┘ │
└─────────────────────────────────┘
```

**Visual direction**
- Dark background with one accent colour. Suggestion: a calm green for "under target" that shifts to amber within 10% of the target and to muted red once you're over. The big number itself changes colour, so you don't need to read anything else.
- One typeface with tabular figures so numbers don't shift as they change.
- The big number uses Rune's rolling digits (see `examples/odometer` in the Rune repo). It rolls down each time you log something.
- The progress line under the number is a stroked `Shape` with `live_trim`. It animates to the new fraction without a rebuild.
- A pull-down or a swipe sideways on the date moves between days. Past days use the same screen in a read-only tint.

**Graph**
- Show 30 days by default. Tapping it cycles through 90 days and 1 year.
- Draw the trend line with `stroke_path`. Show daily weigh-ins as small faint dots and the target weight as a dashed horizontal line.
- The label above the graph shows the current trend weight and the weekly rate. The trend weight is the number to care about, not today's scale reading.
- If you haven't weighed in for more than 3 days, the graph just has a gap. It doesn't nag.

**Macros**
- Show three thin bars with grams in the form `eaten/target`.
- Quick-add calories carry no macros, so the bars can lag behind the calorie number. That's expected. Show a tiny "·" next to the number when some calories today have no macros.

---

### 2.1 Widget

A home-screen widget repeats the top of the home screen: calories left (or over), coloured like the app, and the three buttons (Food / exercise, Scan, Add weight).
- The app writes `widget.json` (today, the number, its tone, the target, dark or light) whenever it changes, and asks Android to redraw the widget.
- The buttons open `loser://food`, `loser://scan` and `loser://weight`: today's home with that sheet open. The number opens the app.
- When a new diary day starts before the app is opened again, the widget shows the whole target. Steps walked since the app was last open show up after it next opens.

## 3. Logging flows

### 3.1 Quick calories (the `kcal` button)
1. Tap `kcal`. A bottom sheet with a large number pad slides up, and the keyboard is never used.
2. Type the number. A **+ / −** toggle sits next to it and defaults to +. Use − for corrections or a cheat-day refund.
3. Optionally tap one of up to 4 **recent labels** ("Lunch", "Coffee", …). Tapping one fills in both the label and its last kcal value.
4. Tap ✓. The sheet closes, the big number rolls down, and you've used 3 taps.

The sheet also has an optional field for protein, carbs and fat, closed by default, for people who know the macros.

### 3.2 Weight (the `kg` button)
- The same number-pad sheet appears, already filled with yesterday's weight, so you usually only change the last digit or two.
- Logging a second weight on the same day replaces the first.

### 3.3 Scan (the `scan` button)
See section 4.

### 3.4 Search
Search lives inside the `kcal` sheet, so the home screen keeps three buttons. The sheet has a slim search field above the number pad:
- **Type digits** and it acts as quick kcal, as before.
- **Type letters** and the number pad gives way to search results immediately. This happens on the first letter, with no extra screen.

Results appear in this order, as one list:
1. **Your meals** (marked with a small ◆).
2. **Your products**, everything you've scanned, searched before or created.
3. **Built-in common foods** (about 216: fruit, vegetables, meat, fish, dairy, staples, nuts, drinks, and Uruguayan everyday foods). Search matches their English and Spanish names, with or without accents. They're ordinary products, so you can edit or delete them. Open Food Facts was dropped: too many duplicates and too few local products. `tools/seed_foods.py` built the list from OFF medians, checked against reference values.

**Ranking within local results:** prefix matches come first, then by how often and how recently you logged the item. Your usual oats should be the first result after typing "oa".

Tapping a result opens the **amount** step:
- A large number pad for grams.
- Chips for the product's serving sizes ("1 bar · 45 g") and the amount you used last time.
- For meals, the chips are portions ("1 portion", "½") as well as grams.

**Making a product by hand:** the last row of search results is always "＋ New product 'greek yog…'". It opens the same confirm screen the AI scan uses, but empty and with the name already filled in. Fill in kcal and macros per 100 g, or per serving with a weight.

### 3.5 Meals
A meal is a named list of **components**. Each component is either:
- **a product** with an amount ("Oats, 60 g"), whose values come from the product, or
- **a manual ingredient**, a name plus kcal and, optionally, P/C/F ("Olive oil splash, 90 kcal, 10 g F"). Use it for things you won't bother making a product for.

**Meal editor (one screen):**
```
┌─────────────────────────────────┐
│  ← Overnight oats          Save │
│                                 │
│  612 kcal · P 38 · C 74 · F 16  │  ← live totals
│                                 │
│  Oats               60 g   228  │  ← tap the grams to change them
│  Greek yoghurt     150 g   146  │
│  Blueberries        80 g    46  │
│  Honey (manual)            100  │
│  Whey               30 g    92  │
│                                 │
│  ＋ Add item                    │  ← same search as the kcal sheet,
│                                 │    plus a "manual ingredient" row
│  Makes  [ 1 ] portions          │
│  Cooked weight  [ — ] g         │  ← optional
└─────────────────────────────────┘
```

- **Portions:** "Makes 4 portions" divides the totals so you can log "1 portion" of a batch.
- **Cooked weight (optional):** for batch cooking. Enter the finished weight of the pot, then log what you actually served in grams ("320 g of chilli"). The app works out per-100 g values from the total, which fixes water loss and gain during cooking.
- **Ways to create a meal:**
  - "＋ New meal" in search.
  - Long-press entries in today's list, choose "Save as meal", and they become the components. Quick kcal entries become manual ingredients.
- **Logging a meal** adds one entry to today's list ("◆ Overnight oats · 612"). Tap it to change the portion size. Tapping "Adjust" swaps one ingredient or amount for **today only**, without editing the saved meal.
- **Logged entries store a snapshot** of their kcal and macros. Editing a meal or product later never changes history.

---

## 4. Label scanning with AI

```
scan ─► barcode ─► in local DB? ── yes ─► amount ─► log
                      │ no
                      ▼
          photograph nutrition label
                      ▼
          vision model → JSON (per 100 g)
                      ▼
          sanity check (kcal ≈ 4P + 4C + 9F)
                      ▼
          confirm screen (pre-filled, editable) ─► save ─► amount
```

### 4.1 Barcode
- **Android:** use Google's code scanner (`play-services-code-scanner`). It shows its own camera UI, needs no camera permission, and returns the EAN as a string. Call it through a small Kotlin class over JNI, the same way Talaria handles notifications (`src/android.rs`).
- **Desktop:** scanning isn't needed. Type a barcode or search your own foods.
- Without a barcode (deli items, bakery), skip straight to the label photo and store the product under a generated id.

### 4.2 Label photo
- **Android:** use `ACTION_IMAGE_CAPTURE` through the same Kotlin bridge. Downscale the photo to about 1024 px on the long side before upload.
- The prompt on the camera screen reads: "Photograph the nutrition table, not the front."
- Optional second photo of the product name or front, for naming only.

### 4.3 Model call
- **Built:** the app calls the provider chosen in Settings (Anthropic, OpenAI, Google Gemini, DeepSeek, OpenRouter) with the user's own key, stored in the app's private `settings.json`. No key ships inside the app.
- **Own endpoint:** an alternative provider. `worker/` is a Cloudflare Worker that holds the Anthropic key, serving `POST /v1/label` behind a bearer token. Request **structured output** that follows this schema:

```json
{
  "name": "string | null",
  "brand": "string | null",
  "per_100": "g | ml",
  "kcal": 0, "protein": 0, "carbs": 0, "sugar": 0, "fat": 0, "sat_fat": 0, "fibre": 0, "salt": 0,
  "servings": [{ "label": "1 bar", "grams": 45 }],
  "confidence": "high | medium | low",
  "notes": "string | null"
}
```

- Store values **per 100 g or 100 ml** as the truth, and treat servings as shortcuts.
- If the label shows only per-serving values, the model converts them using the stated serving weight and says so in `notes`.
- If the label shows kJ only, convert it to kcal (÷ 4.184).

### 4.4 Validation
- Check `|kcal − (4P + 4C + 9F)| / kcal`. A result over 15% (fibre and alcohol explain small gaps) marks the field amber on the confirm screen.
- Flag kcal over 900 per 100 g and any macro over 100 g per 100 g as certain errors.
- If confidence is low, the confirm screen opens with the kcal field focused.

### 4.5 Confirm screen
- Shows the name, the four main numbers in large type and the rest collapsed. Every field is editable.
- A single **Save** button saves the food and goes to the amount step, so the scan ends in a log entry without a separate trip.

### 4.6 Cost
- Each product needs one model call, ever. After that it's a local barcode hit.
- Expect a handful of new products a week once your regular shop is covered.

---

## 5. Targets and maths

- **Setup** (one screen, first launch only): sex, age, height, current weight, goal weight, and a pace of 0.25, 0.5 or 0.75 kg a week.
- **Starting calorie target:** Mifflin-St Jeor BMR × an activity factor, minus the deficit for the chosen pace (7 700 kcal per kg ÷ 7 per day).
- **Adaptive target (after 3 weeks of data):** estimate your real maintenance from the trend weight change against logged intake:
  `maintenance ≈ avg_intake − (Δtrend_kg × 7700 / days)`.
  Show a single line in settings, such as "Your maintenance looks like ~2 450 kcal. Update target?", and change nothing without a tap.
- **Trend weight:** an exponential moving average with α ≈ 0.1, in the style of The Hacker's Diet. Missing days are skipped, not filled in.
- **Macro targets:** protein defaults to 1.6–2.0 g per kg of goal weight, fat to 25% of kcal, and carbs take the rest. All three can be edited.
- **The day rolls over at 04:00**, not midnight, so a late snack counts toward the evening it belongs to.

---

### 5.1 Steps (Health Connect)
- Optional (Settings → You). The day's step total comes from Health Connect: on opening, every 5 minutes while open, and on tapping the entry.
- A **Steps** entry heads each day's list, `+kcal` = steps × 0.415 × height × 0.5 kcal/kg/km × weight. It adds to the day's budget: remaining = target − eaten + steps.
- The target stays apart from steps, but with steps on it assumes sedentary (BMR × 1.2) so walking isn't counted twice; measured maintenance uses food minus step calories.
- Steps count by calendar date (midnight to midnight, like steps apps), stored in `steps.json` and exported in the CSV.

- **Step goal:** the steps that cover about 40 % of the pace's daily deficit at the latest weight and height, rounded to 500, between 6 000 and 12 000 (9 000 from age 65). At or below the goal weight it is 8 000. The home steps row shows it with a progress bar.
- **Goal met:** the first time each day the goal is met on the home screen (on opening the app, or when a refresh crosses it), a short celebration plays: a ring with a check, a shock wave, and confetti. It plays once a day (`steps_celebrated` in the settings).

## 6. Data

Store an append-only event log (JSON lines) on the device. The current state is rebuilt from it at startup, which is instant at this scale.

```
{"t":"2026-12-14T08:10","k":"food","kcal":420,"p":24,"c":55,"f":11,"label":"Oats & yoghurt","food":"5012345678900","g":250}
{"t":"2026-12-14T18:40","k":"quick","kcal":-200,"label":"Correction"}
{"t":"2026-12-14T07:02","k":"weight","kg":82.9}
{"t":"...","k":"delete","id":"..."}
```

- Products go in `foods.json`, keyed by barcode or by a generated id (`g:…` for built-in foods). Each product records its source: `generic`, `ai` or `manual`.
- Meals go in `meals.json`. Each meal holds a name, its components, a portion count and an optional cooked weight:
  ```
  {"id":"m_7f3a","name":"Overnight oats","portions":1,"cooked_g":null,
   "items":[{"food":"5012345678900","g":60},
            {"manual":"Honey","kcal":100,"p":0,"c":27,"f":0}]}
  ```
- Log events for meals reference the meal id **and** carry the full kcal/macro snapshot (see 3.5).
- Search ranking uses log counts and last-used dates, rebuilt from the log at startup. Nothing extra is stored for it.
- **Sync:** not built. An append-only log would merge by putting events in order, so adding sync later needs no conflict handling.
- **Export:** a CSV of days and weights from settings. Your data is never trapped in the app.

---

## 7. Project layout

```
loser/
  Cargo.toml          rune (same pinned rev as Talaria), serde, chrono, ureq
  src/
    lib.rs            App, State, actions
    main.rs           desktop entry (previews: --snap)
    data.rs           event log, foods, meals, settings, units
    calc.rs           EMA trend, weekly rate, targets, adaptive maintenance, label checks
    net.rs            own-endpoint client
    ai.rs             label reading via each provider
    search.rs         local ranking
    graph.rs          weight chart
    theme.rs          OLED Mono palette (dark and light), type, widgets
    view.rs           home
    sheets.rs         kcal, weight, amount, entry actions
    pages.rs          product, meal, settings, scan, products list
    android.rs        JNI bridge: code scanner, camera, share
  android/            Gradle project, LoserActivity, LoserBridge, build.sh
  worker/             optional Cloudflare Worker label endpoint
  assets/icon.png
```

Reuse from Talaria: the Android build script, the release script pattern, the JNI bridge approach and the update checker.

---

## 8. Milestones

| # | Scope | Done when |
|---|-------|-----------|
| **1** | Home screen, quick kcal ±, weight entry, trend graph, event log, setup screen | You can use it daily with no other app |
| **2** | Local products (manual), search in the kcal sheet, amount step, macros, day navigation | Your regular foods log by typing two letters |
| **3** | Meals: editor, product + manual ingredients, portions, cooked weight, save from today's list | Repeat meals take 2 taps |
| **3b** | Barcode scan, built-in common foods | Common foods log from search; your products from a scan |
| **4** | Label-photo AI scan, provider settings, confirm screen, validation | Unknown products are added in under 15 seconds |
| **5** | Adaptive target, CSV export, units, light mode | Polish |

**Rule:** don't start milestone 2 until milestone 1 has been in daily use for 2 weeks.

---

## 9. Open questions

- ~~Units~~: metric or imperial (lb, in, oz), set in Settings; stored metric.
- ~~Where the scan endpoint lives~~: direct provider calls, with `worker/` optional.
- Should there be a home-screen widget on Android showing calories left? It would fit the "zero friction" rule, but it's extra platform work.
