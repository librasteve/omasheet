---
title: Halden Systems · Development workstation
files: [developers.omx]
---

<link rel="stylesheet" href="proposal.css">

<header><svg width="34" height="34" viewBox="0 0 34 34" aria-hidden="true"><path d="M17 1 31 9v16l-14 8L3 25V9z" fill="#13827e"/><path d="M11 10v14M23 10v14M11 17h12" stroke="#fff" stroke-width="3" fill="none"/></svg><b>HALDEN SYSTEMS</b><span>Capital purchase proposal<br>HS-IT-0042 · 27 November 2026</span></header>

# Development workstation

## Request

Approval to spend **{{ Builds[Total; 1] }} plus sales tax** on one desktop workstation. Moving {{ LocalShare }} of our paid AI coding work onto it would repay that in **{{ Breakeven[; PaidModel == ApiModel and Share == LocalShare].Months }} months**.

## 1. Demand

One developer's coding agent uses about this many tokens in a week. These are estimates, not measurements.

{{ Workload }}

Spread over a {{ WorkWeek }} working week, the output averages {{ Throughput[Rate; 2] }}.

## 2. Options considered

### Paid models

{{ Models |> select(Model, Weekly) }}

{{ ApiCost }}

### Local models

These are free to use on Omarchy, on the proposed graphics card. The time is for a whole week's work.

{{ Local |> select(Model, OutputRate, WeekTime) }}

Local models are weaker than the paid ones, so only part of the work would move to them.

### Hardware

{{ Builds |> select(Build, Tower, ScreenCost, Total) }}

- **Graphics card.** Of the cards that average at least {{ TargetFps }} at 1440p, the {{ GraphicsCard }} gives the most graphics performance for its price, and has {{ Gpu[; Card == GraphicsCard].Vram }} of memory.
- **Processor.** The {{ Processor }} is strong in games but weaker on heavily parallel work: it scores {{ Cpu[; Chip == Processor].MultiCore }} in the multi-core benchmark, against {{ Cpu[; Chip == 'Core Ultra 7 270K Plus'].MultiCore }} for the Core Ultra 7 270K Plus, which needs a different motherboard, not priced.

## 3. Recommendation

Buy the **Recommended** build and move {{ LocalShare }} of the work from {{ ApiModel }} to {{ LocalModel }}.

```omx
=sheet Order

Cost : Currency[USD; $]

| Part                 | Item               | Cost                   |
| -------------------- | ------------------ | ---------------------- |
| Processor            | = Machine[Item; 0] | = Machine[Price; 0]    |
| Graphics card        | = Machine[Item; 1] | = Machine[Price; 1]    |
| Motherboard          | = Machine[Item; 2] | = Machine[Price; 2]    |
| Cooler               | = Machine[Item; 3] | = Machine[Price; 3]    |
| Power supply         | = Machine[Item; 4] | = Machine[Price; 4]    |
| Case                 | = Machine[Item; 5] | = Machine[Price; 5]    |
| Memory               | = Ram[Item; 1]     | = Ram[Price; 1]        |
| Storage              | = Disk[Item; 1]    | = Disk[Price; 1]       |
| Display              | = Display[Item; 1] | = Display[Price; 1]    |
| Keyboard             | = Machine[Item; 6] | = Machine[Price; 6]    |
| Operating system     | = Machine[Item; 7] | = Machine[Price; 7]    |
| **Total before tax** |                    | = [Cost; 0..*-1].sum() |

=end sheet
```

### Savings

| Measure                      | Value                         |
| ---------------------------- | ----------------------------- |
| Share of work moved local    | {{ LocalShare }}              |
| Paid model cost a week       | {{ Savings.ApiPerWeek }}      |
| Saved a week                 | {{ Savings.SavedPerWeek }}    |
| Power a week                 | {{ Savings.PowerPerWeek }}    |
| Net saving a year            | {{ Savings.SavedPerYear }}    |
| Break-even date              | {{ Breakeven[; PaidModel == ApiModel and Share == LocalShare].Date }} |
| Return after inflation, 3 years | {{ Returns[; PaidModel == ApiModel and Share == LocalShare].RealReturn }} a year |

{{ BreakEven }}

### How the share moved local changes the case

Months to break even, and the yearly return after inflation over three years:

```omx
=sheet ByShare

OpusReturn   : Percent[.1f]
SonnetReturn : Percent[.1f]

| Moved | OpusMonths | OpusReturn | SonnetMonths | SonnetReturn |
| ----- | ---------- | ---------- | ------------ | ------------ |
| 20%   | *          | *          | *            | *            |
| 40%   | *          | *          | *            | *            |
| 60%   | *          | *          | *            | *            |
| 80%   | *          | *          | *            | *            |

OpusMonths   := Breakeven[; PaidModel == 'Claude Opus 5.5' and Share == Moved].Months
OpusReturn   := Returns[; PaidModel == 'Claude Opus 5.5' and Share == Moved].RealReturn
SonnetMonths := Breakeven[; PaidModel == 'Claude Sonnet 5.5' and Share == Moved].Months
SonnetReturn := Returns[; PaidModel == 'Claude Sonnet 5.5' and Share == Moved].RealReturn

=end sheet
```

The case depends on the share: against the cheaper Claude Sonnet 5.5 it is much weaker.

## Points for approval

- **Assumptions:** the workload and the share moved local are estimates. We should measure both in the first month.
- **Returns:** they count the whole machine against model savings, with no resale value after three years.
- **Not included:** sales tax, delivery, a mouse and assembly time.
- **Prices:** several are Black Friday offers, and all come from published listings and trackers, to be confirmed before ordering. Sources are listed in the workbook.
- **Technical check:** compatibility of the parts is still to be confirmed.

| Approval     | Name | Signature | Date |
| ------------ | ---- | --------- | ---- |
| Line manager |      |           |      |
| Accounts     |      |           |      |

<footer>Halden Systems · Internal · Software Development</footer>
