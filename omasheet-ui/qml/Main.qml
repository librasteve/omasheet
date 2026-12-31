// Copyright (c) 2026 Stephen Roe

import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Dialogs as Dialogs
import QtQuick.Layouts
import io.omacom.omasheet

ApplicationWindow {
    id: win
    width: 1180
    height: 760
    minimumWidth: 640
    minimumHeight: 420
    visible: true
    title: (file.modified ? "* " : "") + file.fileName + " - Omasheet"

    // ---- theme -------------------------------------------------------------

    readonly property color pageColor: file.themeBackground
    readonly property color textColor: file.themeForeground
    readonly property color accentColor: file.themeAccent
    readonly property color selectionFill: file.themeSelection
    readonly property color mutedColor: file.themeMuted
    // A unit shown after its number: the text color, slightly muted.
    readonly property color unitColor: Qt.tint(textColor, Qt.rgba(mutedColor.r, mutedColor.g, mutedColor.b, 0.65))
    // `code` in Markdown text: monospace, in the accent leaning on the text.
    readonly property color codeColor: Qt.tint(textColor, Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.8))
    readonly property color errorColor: file.themeError
    readonly property color warningColor: file.themeWarning
    readonly property color lineColor: Qt.rgba(textColor.r, textColor.g, textColor.b, 0.14)
    readonly property color panelColor: Qt.rgba(textColor.r, textColor.g, textColor.b, 0.05)
    readonly property color computedTint: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.07)
    // The columns the plot in the pane shows: their heads, and their cells.
    readonly property color plottedHeadTint: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.24)
    readonly property color plottedTint: Qt.rgba(accentColor.r, accentColor.g, accentColor.b, 0.13)
    // The backing of what is drawn over the sheet: a cell opened out to the
    // lines it holds, the formula box open to several of them. Opaque: what
    // is under it is covered rather than read through, the border being
    // what says it is lying over the sheet.
    readonly property color overColor: Qt.rgba(pageColor.r, pageColor.g, pageColor.b, 1.0)

    // The size the desktop is set to: on Omarchy `[font] base-size`, which
    // `omarchy display text size` writes and its own shell scales from, so
    // omasheet reads as the rest of the desktop does. 14 where there is no
    // desktop to ask, which is the size it was before it asked.
    //
    // Two pixels more than the desktop: a grid of monospace reads smaller
    // than the desktop's own face at the same size, and a sheet is read a
    // cell at a time rather than a line at a time.
    readonly property int baseFontSize: {
        var desktop = file.desktopFontSize();
        return desktop > 0 ? Math.max(8, Math.min(40, desktop + 2)) : 14;
    }
    // Whether the formula box is open to four lines, for a formula written
    // over several of them.
    property bool formulaOpen: false
    // The cell opened out to every line it holds, as {tab, row, col}, or
    // null. A cell is one line tall, so one holding a newline shows its
    // first line and a caret; the caret opens it over the rows below.
    property var openCell: null
    function openCellAt(row, col) {
        openCell = openCell && openCell.tab === tab && openCell.row === row && openCell.col === col
            ? null : { tab: tab, row: row, col: col };
    }
    // Ctrl+plus and Ctrl+minus change the size, and everything scales from
    // it. The size zoomed to is kept per user, so the next launch opens at
    // it; Ctrl+0 forgets it and goes back to the desktop's.
    property int fontSize: {
        var saved = file.savedFontSize();
        return saved > 0 ? Math.max(8, Math.min(40, saved)) : baseFontSize;
    }
    // The smaller sizes are a share of it rather than so many pixels off,
    // so they keep their proportions at any size: a fixed `- 3` is a tenth
    // off at 30 and a third off at 9. The shares are Omarchy's own type
    // scale, and 8px is the floor, as it is there.
    // The top of the bottom bar, in the window: no popup's list goes below it.
    readonly property real barTop: height - footerBar.height
    // How tall a list can be where it is, given the room from its top to the bar
    // less `below`, what is under it in its box (its handle and its buttons).
    function roomFor(list, anchor, below) {
        // `anchor` is read for its position, so that this is worked out again
        // when the box is moved.
        var top = list.mapToItem(null, 0, anchor * 0).y;
        var room = barTop - top - below;
        return isFinite(room) ? Math.max(Math.round(fontSize * 5), room) : 100000;
    }
    // Tab and Shift+Tab round the controls of a box: `item` is the one with the
    // keyboard, and the box it is in says, in a `ring()` on its contents, which
    // controls there are. False where it is in none, and the key goes its way.
    function cycle(item, dir) {
        var p = item.parent;
        while (p && typeof p.ring !== "function")
            p = p.parent;
        if (!p)
            return false;
        var items = p.ring().filter(function(i) { return i.visible && i.enabled; });
        if (items.length === 0)
            return false;
        var at = items.indexOf(item);
        var next = at < 0 ? (dir > 0 ? 0 : items.length - 1) : (at + dir + items.length) % items.length;
        items[next].forceActiveFocus(dir > 0 ? Qt.TabFocusReason : Qt.BacktabFocusReason);
        return true;
    }
    readonly property int smallSize: Math.max(8, Math.round(fontSize * 0.917))
    readonly property int captionSize: Math.max(8, Math.round(fontSize * 0.833))
    readonly property int noteSize: Math.max(8, Math.round(fontSize * 0.786))
    // The type line of a column's head, a little larger than the notes.
    readonly property int typeSize: Math.max(9, Math.round(fontSize * 0.857))
    readonly property int fineSize: Math.max(8, Math.round(fontSize * 0.714))
    // Dialogs are set a little smaller than the file.
    readonly property int dialogSize: captionSize
    readonly property int rowHeight: fontSize * 2
    readonly property int headerHeight: Math.round(fontSize * 3.3)
    // Wide enough for the last row's number: a digit of the caption font is
    // about 0.62 of its size, with a font-size of room beside it.
    readonly property int numberWidth: Math.round(Math.max(fontSize * 3.4,
        captionSize * 0.62 * String(Math.max(0, (sheet ? sheet.nrows : 0) - 1)).length + fontSize * 1.2))
    readonly property int gutterWidth: numberWidth + rowCaretWidth
    // The corner's level buttons: each as wide as this, and a row's carets
    // stand under the buttons, the first level under the button 1.
    readonly property int levelButtonWidth: Math.max(10, Math.round(fontSize * 1.1))
    readonly property int levelPitch: levelButtonWidth + 1
    readonly property real caretSpan: Math.round(noteSize * 0.95)
    readonly property int cornerNeed: hasBlocks
        ? Math.ceil(caretSpan + 1 + Math.max(rowLevelCount, colLevelCount) * levelPitch + 6) : 0
    // Where the caret of a row block `depth` deep stands: centred under the
    // corner's button of the same number, the buttons being numbered from 0
    // as the depths are.
    function rowCaretX(depth) {
        var count = rowLevelCount;
        var left = rowCaretWidth - 3 - (count - depth) * levelPitch + 1;
        return left + levelButtonWidth / 2 - caretSpan / 2;
    }
    onFontSizeChanged: { wrapTimer.restart(); Qt.callLater(function() { win.measure(); win.reveal(); }); }

    function zoom(step) {
        fontSize = step === 0 ? baseFontSize : Math.max(8, Math.min(40, fontSize + step));
        file.saveFontSize(step === 0 ? 0 : fontSize);
    }

    Material.theme: file.darkMode ? Material.Dark : Material.Light
    Material.accent: accentColor
    Material.background: pageColor
    Material.foreground: textColor
    color: pageColor
    // Qt has no "monospace" alias on macOS, where the name falls through to
    // a proportional face; Menlo ships with every Mac. Nor on Windows, where
    // it can land on a symbol face; Consolas ships with every Windows.
    readonly property string monoFamily: Qt.platform.os === "osx" ? "Menlo"
        : Qt.platform.os === "windows" ? "Consolas" : "monospace"
    font.family: monoFamily
    font.pixelSize: fontSize
    // No ligatures: `|>`, `==` and `:=` are shown as they are typed.
    font.features: { "calt": 0, "liga": 0 }

    FontMetrics {
        id: metrics
        font.family: win.monoFamily
        font.pixelSize: win.fontSize
        font.features: win.font.features
    }
    // The header's type line, which is set smaller.
    FontMetrics {
        id: noteMetrics
        font.family: win.monoFamily
        font.pixelSize: win.typeSize
        font.features: win.font.features
    }

    // ---- document state ----------------------------------------------------

    // The file, shared with every other window open on it.
    required property File file
    // Whether this is the only window on the file.
    property bool alone: true
    // Asks for another window on the same file, showing the sheet `tab`.
    signal newWindow(int tab)
    // A new file, or one chosen to open, each a document and a window of its own.
    signal newFile()
    signal openFile(url where)
    // The window has closed for good.
    signal dismissed()

    // The parsed snapshot, and the tabs made from it: one per sheet, plus
    // the constants shown as a sheet of their own.
    property var snap: ({ sheets: [], consts: [], problems: [] })
    property var tabs: []
    property int tab: 0
    // Another sheet is another formula and another cell. A tab is pressed
    // with the mouse, which leaves the box holding the keyboard and the
    // sheet it was opened on, so the grid takes it back here.
    onTabChanged: {
        formulaOpen = false;
        grid.forceActiveFocus();
        resetBox();
        // The pane follows the sheet.
        plotIndex = 0;
        plotTimer.restart();
    }
    readonly property var sheet: tab < tabs.length ? tabs[tab] : emptySheet
    readonly property var emptySheet: ({ name: "", columns: [], rows: [], nrows: 0, paged: false, sampled: false, isConsts: false })
    property var colWidths: []
    property real totalWidth: 0
    // How far the text of a cell being edited in the last column runs on past
    // it, which the columns are widened by while it does so.
    property real editSpill: 0
    onEditSpillChanged: {
        if (editSpill > 0)
            Qt.callLater(function() {
                hflick.contentX = Math.max(hflick.contentX,
                    win.gutterWidth + win.totalWidth + win.editSpill - hflick.width);
            });
    }

    // A frame drawn alone can be shown late, when the next one comes: moving
    // up or down a row draws just the one. So each last frame is drawn twice.
    property bool drawnAgain: false
    onFrameSwapped: {
        // The spinner `busy` shows is on the screen: its work can begin.
        if (busyWork !== null)
            busyStart.drawn = true;
        drawnAgain = !drawnAgain;
        if (drawnAgain)
            update();
    }

    property int curRow: 0
    property int curCol: 0
    // A cell opened out to its lines closes when the cursor leaves it, by
    // the keyboard or by a click: the lines are drawn over the rows below,
    // and nothing in them says which cell they belong to.
    onCurRowChanged: cursorMoved()
    onCurColChanged: cursorMoved()
    function cursorMoved() {
        closeOpenCell();
        // Not mid-edit: the cell being typed in echoes into the box, and
        // that is what should be read there.
        if (!editing)
            resetBox();
    }
    function closeOpenCell() {
        if (openCell && (openCell.tab !== tab || openCell.row !== curRow || openCell.col !== curCol))
            openCell = null;
    }
    property int anchorRow: 0
    property int anchorCol: 0
    readonly property int selTop: Math.min(curRow, anchorRow)
    readonly property int selBottom: Math.max(curRow, anchorRow)
    readonly property int selLeft: Math.min(curCol, anchorCol)
    readonly property int selRight: Math.max(curCol, anchorCol)
    // Whole rows or columns picked one by one with ⌘-click (Ctrl-click
    // elsewhere), besides the run the cursor is in: `[first, last]` each,
    // of rows if `extraRows`, else of columns. They count only while whole
    // lines of that kind are selected.
    property var extraLines: []
    property bool extraRows: false
    readonly property bool disjoint: extraLines.length > 0
        && selKind === (extraRows ? "row" : "column")
    // Every run selected, the cursor's among them, in order, with runs that
    // meet made one.
    readonly property var lineRanges: {
        var rowsKind = disjoint ? extraRows : selKind === "row";
        var own = rowsKind ? [selTop, selBottom] : [selLeft, selRight];
        if (!disjoint)
            return [own];
        var all = extraLines.concat([own]).slice().sort(function(a, b) { return a[0] - b[0]; });
        var out = [];
        for (var k = 0; k < all.length; k++) {
            var last = out.length > 0 ? out[out.length - 1] : null;
            if (last !== null && all[k][0] <= last[1] + 1)
                last[1] = Math.max(last[1], all[k][1]);
            else
                out.push([all[k][0], all[k][1]]);
        }
        return out;
    }
    // Whether row (or column) `i` is in one of the runs picked besides the
    // cursor's.
    function inExtra(rows, i) {
        if (!disjoint || rows !== extraRows)
            return false;
        for (var k = 0; k < extraLines.length; k++)
            if (i >= extraLines[k][0] && i <= extraLines[k][1])
                return true;
        return false;
    }
    // The lines selected, one by one, as `copyLines` takes them: `3,5,6`.
    function lineList() {
        var out = [];
        lineRanges.forEach(function(r) {
            for (var i = r[0]; i <= r[1]; i++)
                out.push(i);
        });
        return out;
    }
    function lineCount() {
        return lineList().length;
    }
    // The columns the Set popups act on: those picked one by one with ⌘-click,
    // else the run the cursor is in.
    function selCols() {
        if (disjoint && !extraRows)
            return lineList();
        var out = [];
        for (var c = selLeft; c <= selRight; c++)
            out.push(c);
        return out;
    }
    // The same as runs of columns, `[first, last]` each.
    function selRuns() {
        return disjoint && !extraRows ? lineRanges : [[selLeft, selRight]];
    }
    // ⌘-click on row number or column header `index`: add that line to the
    // selection, or take it out if it is in it; with ⇧, run the latest
    // pick on to it. As in Excel.
    function addLine(rows, index, extend) {
        commitEditing();
        var kind = rows ? "row" : "column";
        if (selKind !== kind) {
            selectLine(rows, index, false);
            return;
        }
        if (extend) {
            selectLine(rows, index, true);
            return;
        }
        var all = lineRanges;
        var hit = all.some(function(r) { return index >= r[0] && index <= r[1]; });
        var left = [];
        if (hit) {
            all.forEach(function(r) {
                if (index < r[0] || index > r[1]) {
                    left.push(r);
                    return;
                }
                if (r[0] < index)
                    left.push([r[0], index - 1]);
                if (index < r[1])
                    left.push([index + 1, r[1]]);
            });
            if (left.length === 0)
                return;
        } else {
            left = all.concat([[index, index]]);
        }
        var run = left.pop();
        extraRows = rows;
        extraLines = left;
        setRun(rows, run[0], run[1]);
    }
    // Whole rows or columns `first` to `last`, as the cursor's run, leaving
    // any others picked as they are.
    function setRun(rows, first, last) {
        byRow = rows;
        byCol = !rows;
        if (rows) {
            anchorCol = Math.max(0, sheet.columns.length - 1);
            curCol = 0;
            anchorRow = first;
            curRow = last;
        } else {
            anchorRow = Math.max(0, sheet.nrows - 1);
            curRow = 0;
            anchorCol = first;
            curCol = last;
        }
        reveal();
    }
    // What cut and paste say of a disjoint selection, as Excel does.
    readonly property string disjointNot: "That does not work on rows or columns picked one by one."
    // What is being done that takes a while, said in the status bar beside
    // a spinner, or "". `busy` says it, lets that frame be drawn, and then
    // does the work: the work holds the app's thread, but the spinner is
    // turned by the render thread, so it goes on turning.
    property string busyText: ""
    property var busyWork: null
    function busy(text, work) {
        if (busyWork !== null) {
            work();
            return;
        }
        busyText = text;
        busyWork = work;
        busyStart.restart();
    }
    function runBusy() {
        busyStart.stop();
        var work = busyWork;
        if (work === null)
            return;
        try {
            work();
        } finally {
            busyWork = null;
            busyText = "";
        }
    }
    Timer {
        // The frame with the spinner is drawn, or a moment has passed in
        // which it would have been.
        id: busyStart
        property bool drawn: false
        interval: 16
        repeat: true
        onTriggered: if (drawn || ++tries > 6) win.runBusy()
        property int tries: 0
        function restart() { drawn = false; tries = 0; start(); }
    }

    // Count, Sum and Mean of the cells selected, for the status bar, or ""
    // for one cell. Worked out once the selection has stopped changing:
    // moving the cursor sets one end and then the other, and in between
    // the selection can be the whole of a table of millions of rows.
    property string selSummary: ""
    property int summaryAsked: 0
    readonly property string selKey: [tab, selTop, selLeft, selBottom, selRight].join(",")
    onSelKeyChanged: summarize()
    onSnapChanged: summarize()
    Connections {
        target: win
        function onFilterShownChanged() { win.summarize(); }
    }
    function summarize() {
        summaryAsked++;
        selSummary = "";
        summaryTimer.restart();
    }
    // The exchange rates change about once a day: fetched as the app starts,
    // and again every few hours it is left open. A fetch that fails leaves
    // the rates as they were.
    // Only where the file has money in it: others have no use for them.
    Timer {
        interval: 4 * 60 * 60 * 1000
        running: true
        repeat: true
        onTriggered: if (file.ratesNote.length > 0) file.updateRates()
    }
    Timer {
        interval: 500
        running: true
        onTriggered: if (file.ratesNote.length > 0) file.updateRates()
    }
    Timer {
        id: summaryTimer
        interval: 150
        onTriggered: {
            var several = !win.sheet.isConsts && win.tabs.length > 0
                && (win.selTop !== win.selBottom || win.selLeft !== win.selRight);
            if (!several || !win.snap) {
                win.selSummary = "";
                return;
            }
            // A big one is added up on a worker, and `summarized` brings it,
            // unless the selection has moved on by then.
            win.summaryAsked++;
            var text = file.askSummary(win.summaryAsked, win.tab, win.selTop, win.selLeft, win.selBottom, win.selRight);
            win.selSummary = text === "\u2026" ? "Adding up\u2026" : text;
        }
    }

    // Where the arrow keys are pointing a formula reference, while one is
    // being typed: -1 when no such pick is under way.
    property int pickRow: -1
    property int pickCol: -1
    // The other corner of a range picked with Shift: the same cell when
    // only one is picked.
    property int pickFromRow: -1
    property int pickFromCol: -1
    // The reference last placed by it, to take back out on the next move.
    property int pickAt: -1
    property int pickLen: 0

    property bool editing: false
    // The box at the top opens with an edit only where what is edited is
    // written over several lines already: one line stays one line until
    // Alt+Enter or the caret beside the box opens it. `commit` closes it
    // again.
    onEditingChanged: {
        if (editing && manyLines())
            formulaOpen = true;
        Qt.callLater(snapX);
    }
    function manyLines() {
        return formulaField.source.indexOf("\n") >= 0;
    }
    // Too narrow for the whole style bar.
    readonly property bool compactBar: width <= 1024
    // The style bar folded away by hand, in a window wide enough for it.
    property bool barFolded: false
    onCompactBarChanged: styleMore.close()
    // A column's name has no spaces: one typed or pasted into `field`
    // becomes `_`, the caret staying where it is.
    function underscoreSpaces(field) {
        var name = field.text.replace(/\s/g, "_");
        if (name === field.text)
            return;
        var at = field.cursorPosition;
        field.text = name;
        field.cursorPosition = at;
    }
    // The source takes the place of the grid while it is shown.
    property bool showSource: false
    onShowSourceChanged: Qt.callLater(function() {
        if (showSource) {
            sourceText.forceActiveFocus();
            showSourceAtSheet();
        } else {
            grid.forceActiveFocus();
        }
    })
    // The source opens at the sheet shown: its declaration a couple of lines
    // below the top, with the cursor at its start.
    function showSourceAtSheet() {
        var lines = sourceText.text.split("\n");
        var name = sheet.name || "";
        var esc = name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
        var decl = sheet.isConsts ? /^const\s/ : new RegExp("^(sheet|view)\\s+" + esc + "(\\s|:|$)");
        var at = 0;
        for (var i = 0; i < lines.length; i++) {
            if (decl.test(lines[i])) {
                sourceText.cursorPosition = at;
                var y = sourceText.positionToRectangle(at).y - 2 * sourceGutter.lineHeight;
                var most = Math.max(0, sourceFlick.contentHeight - sourceFlick.height);
                sourceFlick.contentY = Math.max(0, Math.min(y, most));
                return;
            }
            at += lines[i].length + 1;
        }
    }
    // The plot pane sits beside the grid and draws the file's plots, one at
    // a time. The SVG is made in Rust at the pane's size, in the theme's
    // ink; it is drawn again, after a pause, when the file, the size or the
    // theme changes. It is closed on every open, until it is asked for.
    property bool showPlot: false
    onShowPlotChanged: {
        // The plots and the preview take the same room, so one at a time.
        if (showPlot)
            previewUrl = "";
        plotTimer.restart();
    }
    // The web page in the preview pane, or "" with the pane away.
    property string previewUrl: ""
    readonly property bool showPreview: previewUrl.length > 0
    // The plots and the preview take their share of what the report leaves.
    readonly property int previewWidth: Math.max(fontSize * 18, Math.min(plotShare * (width - reportWidth), width - reportWidth))
    // The report pane, at the far right, and the share of the window it takes.
    property bool showReport: false
    property real reportShare: 0.35
    readonly property int reportWidth: showReport ? Math.max(fontSize * 16, Math.min(reportShare * width, width)) : 0
    // Whether its Markdown is being written, rather than read as a page.
    property bool reportEdit: false
    property string reportHtml: ""
    property bool reportBlank: false
    property string reportError: ""
    // Whether the file has a report to see.
    property bool hasReport: false
    onShowReportChanged: {
        if (!showReport)
            finishReport();
        drawReport();
    }
    // Draw the report as the file now has it, or, while it is being written
    // and not typed into, take up what the file says.
    function drawReport() {
        hasReport = file.reportText().length > 0;
        if (reportEdit) {
            if (!reportEditor.activeFocus)
                reportEditor.text = file.reportText();
            return;
        }
        if (!showReport) {
            // An empty page in the theme's colors, so that the web view is
            // made, and has had its white first paint, before it is seen.
            if (hasReport && reportHtml.length === 0) {
                reportBlank = true;
                reportHtml = themed("<html><head></head><body></body></html>", false);
            }
            return;
        }
        var drawn = hasReport ? JSON.parse(file.reportHtml()) : {};
        reportError = drawn.error || "";
        // The first page to be seen fades in.
        var fade = reportBlank || reportHtml.length === 0;
        reportBlank = false;
        reportHtml = drawn.html !== undefined ? themed(drawn.html, fade) : "";
    }
    // A report's page in the theme's colors. It comes from a file that may
    // be anyone's, so no script of it is run and nothing is fetched.
    function themed(html, fade) {
        var style = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:\">"
            + "<style>html { background: " + pageColor + "; color: " + textColor + "; } a { color: " + accentColor
            + "; } svg { max-width: 100%; height: auto; } body { margin: 1rem auto; }"
            + (fade ? " @keyframes arrive { from { opacity: 0; } } body { animation: arrive 0.3s ease-in; }" : "")
            + "</style></head>";
        return html.replace("</head>", function() { return style; });
    }
    // Keep what has been written of the report.
    function saveReport() {
        if (!reportEdit || reportEditor.text === file.reportText())
            return true;
        var problem = file.setReport(reportEditor.text);
        if (problem.length > 0)
            notice = problem;
        return problem.length === 0;
    }
    function finishReport() {
        if (!reportEdit || !saveReport())
            return;
        reportEdit = false;
        drawReport();
    }
    function editReport() {
        reportEditor.text = file.reportText();
        reportEdit = true;
        reportEditor.forceActiveFocus();
    }
    Timer { id: reportTimer; interval: 400; onTriggered: win.drawReport() }
    // The share of the window the plot pane takes: half until the divider
    // is dragged, and kept as the window is resized.
    property real plotShare: 0.5
    // The settings pane beside it, of a width of its own, and closed on every open, until it is
    // opened. It is made of the plots' width, not added to it.
    property bool showPlotSettings: false
    onShowPlotSettingsChanged: {
        file.savePlotSettings(showPlotSettings);
        // Drawn at once at the new width, once the layout has moved, so that
        // the old picture is not seen stretched while the timer runs.
        Qt.callLater(win.drawPlot);
    }
    // The width of the settings pane, as dragged; and the height of its tile
    // of kinds, 0 until dragged.
    property real plotSettingsPref: 0
    property real kindTilesPref: 0
    property real palettePref: 0
    // The settings may stand under the plot instead, as tall as dragged: where
    // is kept from one run to the next.
    property bool plotSettingsBelow: file.savedPlotSettingsBelow()
    onPlotSettingsBelowChanged: {
        file.savePlotSettingsBelow(plotSettingsBelow);
        Qt.callLater(win.drawPlot);
    }
    property real plotSettingsTall: 0
    readonly property int plotSettingsHeight: showPlotSettings && plotSettingsBelow
        ? Math.round(Math.max(fontSize * 10, Math.min(plotSettingsTall > 0 ? plotSettingsTall : grid.height * 0.45, grid.height - fontSize * 14))) : 0
    readonly property int plotSettingsWidth: showPlotSettings && !plotSettingsBelow
        ? Math.round(Math.max(fontSize * 16, Math.min(plotSettingsPref > 0 ? plotSettingsPref : fontSize * 22, width * 0.45))) : 0
    // What the plots take of the window, settings and all: the divider is
    // here, and it does not move as the settings come and go.
    readonly property int plotTotalWidth: Math.max(fontSize * 18 + plotSettingsWidth, Math.min(plotShare * (width - reportWidth), width - reportWidth))
    readonly property int plotPaneWidth: plotTotalWidth - plotSettingsWidth
    property var plotNames: []
    readonly property var plotKinds: ["line", "bar", "pie", "candle", "scatter", "area", "stacked", "step", "histogram", "box", "heatmap", "waterfall", "bubble", "donut", "hbar", "hstacked", "contour"]
    property var plotAllNames: []
    property var plotParents: []
    property int plotIndex: 0
    onPlotIndexChanged: plotTimer.restart()
    property string plotSvg: ""
    // The size the plot was drawn at, in the pixels its marks are found in.
    property int plotDrawW: 0
    property int plotDrawH: 0
    // What the pane shows of the plot it is on: its controls as written, and
    // the columns of its data; and why the last change to it was refused.
    property var plotInfo: ({ controls: {}, columns: [] })
    property string plotInfoText: ""
    property string plotProblem: ""
    // The columns of the sheet on view that the plot in the pane shows, by
    // index.
    readonly property var plotDrawn: {
        var out = {};
        if (!showPlot || showSource || plotIndex >= plotNames.length
                || plotParents[plotAllNames.indexOf(plotNames[plotIndex])] !== sheet.name)
            return out;
        var drawn = plotInfo.drawn || [];
        for (var c = 0; c < sheet.columns.length; c++)
            if (drawn.indexOf(sheet.columns[c].name) >= 0)
                out[c] = true;
        return out;
    }
    // A plot to go to once the list of them is read again: the new one.
    property string plotWant: ""
    function drawPlot() {
        var all = [], parents = [];
        try { all = JSON.parse(file.plotsJson()); parents = JSON.parse(file.plotParentsJson()); } catch (e) { all = []; }
        // Only a change is taken here too, or the tabs are made again, and flash.
        if (JSON.stringify(all) !== JSON.stringify(plotAllNames))
            plotAllNames = all;
        if (JSON.stringify(parents) !== JSON.stringify(plotParents))
            plotParents = parents;
        // The plot just made or renamed is shown wherever it is from.
        var names = [];
        // The constants have no plots.
        var consts = tabs.length > 0 && sheet.isConsts;
        var here = tabs.length > 0 && !consts ? sheet.name : "";
        for (var i = 0; i < all.length && !consts; i++)
            if (here.length === 0 || parents[i] === here || all[i] === plotWant)
                names.push(all[i]);
        if (JSON.stringify(names) !== JSON.stringify(plotNames))
            plotNames = names;
        if (plotWant.length > 0) {
            var at = names.indexOf(plotWant);
            if (at >= 0) plotIndex = at;
            plotWant = "";
        }
        if (plotIndex >= names.length) plotIndex = 0;
        if (names.length === 0) {
            plotSvg = "";
            plotInfoText = "";
            plotInfo = { controls: {}, columns: [] };
            return;
        }
        // Only a change is taken, so that the controls are not made again, and
        // flash, when the plot is drawn again for no change of theirs.
        var info = file.plotInfoJson(names[plotIndex]);
        if (info !== plotInfoText) {
            plotInfoText = info;
            try { plotInfo = JSON.parse(info); } catch (e) { }
        }
        plotZoomLevel = Math.log2(file.plotZoomOf(names[plotIndex]));
        // Put away, the last drawing is kept, to be there until the next one.
        if (!showPlot)
            return;
        // The tabs may take another line: laid out before the room is measured.
        plotTabs.forceLayout();
        plotHeader.forceLayout();
        var w = Math.max(100, plotPane.width - 24);
        var h = Math.max(100, plotPane.height - plotHeader.height - 36);
        plotDrawW = Math.round(w);
        plotDrawH = Math.round(h);
        plotSvg = file.plotSvg(names[plotIndex], plotDrawW, plotDrawH, win.font.family);
        // What a plot notes of itself, as its bins or its quartiles, is said in the bar.
        var note = /<desc>([^<]*)<\/desc>/.exec(plotSvg);
        plotNote = note ? note[1].replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, "\"").replace(/&amp;/g, "&") : "";
        // A plot that cannot be drawn says why in the bar below.
        if (plotSvg.indexOf("<svg") !== 0) {
            if (plotProblem !== plotSvg) {
                plotProblem = plotSvg;
                refusalRev++;
            }
        } else if (plotProblem.length > 0 && plotProblem === plotDrawError) {
            plotProblem = "";
        }
        plotDrawError = plotSvg.indexOf("<svg") !== 0 ? plotSvg : "";
    }
    property string plotDrawError: ""
    // Whether the plot pane shows the SVG's source in place of the drawing.
    property bool plotSource: false
    // The zoom of the plot on view as a power of two, for its slider.
    property real plotZoomLevel: 0
    property string plotNote: ""
    // Set a control of the plot the pane is on; false, and why, if refused.
    function setPlot(key, value) {
        plotProblem = file.setPlotControl(plotNames[plotIndex], key, value);
        // A refusal is said in the bar below, and lit again if it is repeated.
        if (plotProblem.length > 0)
            refusalRev++;
        return plotProblem.length === 0;
    }
    // A plot of the sheet shown, with the settings pane open to set it up.
    function newPlot() {
        var name = promptDialog.freePlotName();
        var message = file.addPlot(name, "bar", promptDialog.plotSheet());
        if (message.length === 0) {
            plotProblem = "";
            plotWant = name;
            showPlot = true;
            showPlotSettings = true;
        } else {
            plotProblem = message;
            refusalRev++;
        }
    }
    // What was refused is the bar's notice until something else is done.
    property string plotNotice: ""
    onPlotProblemChanged: {
        if (plotProblem.length > 0) {
            notice = plotProblem;
            plotNotice = plotProblem;
        } else if (plotNotice.length > 0) {
            if (notice === plotNotice)
                notice = "";
            plotNotice = "";
        }
    }
    function shortened(text) {
        text = text || "";
        return text.length > 28 ? text.substring(0, 27) + "\u2026" : text;
    }
    Timer { id: plotTimer; interval: 150; onTriggered: win.drawPlot() }

    // ---- notes ---------------------------------------------------------------
    // The notes pane stands at the far left, as the plots do at the right: the
    // notes about the file, this sheet, its columns, rows and cells, each a
    // Markdown card that is shown rendered and edited as source. A note about
    // a column, row or cell is also shown by hovering it, and pinned from the
    // right-click menu.
    property bool showNotes: false
    // The headings and code folded shut in the notes, by note and block.
    property var foldedNotes: ({})
    // The prompts of the file, and what tells the pane's cards apart. The keys
    // change only with the sheet, so that keeping one card's text does not
    // remake the other under the pointer.
    property var promptList: []
    property var noteCardKeys: []
    function cardKey(card) { return card.kind + ":" + card.target; }
    // A note's blocks, each heading and code block with the key it folds by.
    function noteBlocksOf(target, text) {
        var blocks = JSON.parse(file.noteBlocks(text)), seen = ({});
        for (var i = 0; i < blocks.length; i++) {
            var b = blocks[i];
            var what = b.h ? b.t : b.c !== undefined ? "```" + b.c : "";
            if (what.length === 0) continue;
            seen[what] = (seen[what] || 0) + 1;
            b.key = target + "\n" + seen[what] + "\n" + what;
        }
        return blocks;
    }
    // The keys of every heading, or every code block, in the notes pane.
    function noteKeys(code) {
        var keys = [];
        for (var i = 0; i < noteCards.length; i++) {
            var blocks = noteBlocksOf(cardKey(noteCards[i]), noteCards[i].text);
            for (var j = 0; j < blocks.length; j++)
                if (code ? blocks[j].c !== undefined : blocks[j].h !== undefined)
                    keys.push(blocks[j].key);
        }
        return keys;
    }
    // Shut them all, or, where all are shut, open them all.
    function foldNotes(keys) {
        var shut = !allFolded(keys);
        var folded = Object.assign({}, foldedNotes);
        for (var i = 0; i < keys.length; i++)
            folded[keys[i]] = shut;
        foldedNotes = folded;
    }
    function allFolded(keys) {
        return keys.length > 0 && keys.every(function(k) { return foldedNotes[k] === true; });
    }
    // Every note of the file, `{target, text}`, as it was last read.
    property var noteList: []
    // What the pane lists: the note of this sheet, `{target, text}`.
    property var noteCards: []
    // The notes of this sheet, by `s`, `c:Column`, `r:3` and `x:Column:3`.
    property var noteMap: ({})
    // Beside the grid, at the far left, or below it: the mirror of the
    // plots' settings, which stand beside the plot or under it.
    // Kept from one run to the next, for every file and sheet alike: "left",
    // "top" or "bottom".
    property string notesPlace: file.savedNotesPlace()
    onNotesPlaceChanged: file.saveNotesPlace(notesPlace)
    readonly property bool notesBelow: notesPlace === "bottom"
    readonly property bool notesAbove: notesPlace === "top"
    // The size as dragged, 0 until it is.
    property real notesPref: 0
    property real notesTall: 0
    readonly property int notesWidth: Math.round(Math.max(fontSize * 12, Math.min(notesPref > 0 ? notesPref : fontSize * 22, width * 0.6)))
    readonly property int notesHeight: Math.round(Math.max(fontSize * 8, Math.min(notesTall > 0 ? notesTall : fontSize * 13, height * 0.6)))
    // Where the notes below the grid end on the right: at the plots.
    readonly property int notesRight: width - reportWidth - (showPlot ? plotTotalWidth : showPreview ? previewWidth : 0)
    // What the notes take off the foot, for the plots beside them to take back.
    readonly property int notesInset: showNotes && !showSource && notesBelow ? notesHeight : 0
    // And what they take off the head, when they stand above the grid.
    readonly property int notesTopInset: showNotes && !showSource && notesAbove ? notesHeight : 0
    // What a target says as `{kind, sheet, col, row}`, or null.
    function parseNote(target) {
        var m;
        if (target.length === 0) return {kind: "file", sheet: "", col: "", row: -1};
        if ((m = /^(\w+)$/.exec(target))) return {kind: "sheet", sheet: m[1], col: "", row: -1};
        if ((m = /^(\w+)\.(\w+)$/.exec(target))) return {kind: "column", sheet: m[1], col: m[2], row: -1};
        if ((m = /^(\w+)\[\s*;\s*(\d+)\s*\]$/.exec(target))) return {kind: "row", sheet: m[1], col: "", row: parseInt(m[2])};
        if ((m = /^(\w+)\[\s*(\w+)\s*;\s*(\d+)\s*\]$/.exec(target))) return {kind: "cell", sheet: m[1], col: m[2], row: parseInt(m[3])};
        return null;
    }
    function noteTextFor(target) {
        for (var i = 0; i < noteList.length; i++)
            if (noteList[i].target.replace(/\s+/g, "") === target.replace(/\s+/g, ""))
                return noteList[i].text;
        return "";
    }
    function drawNotes() {
        var all = [];
        try { all = JSON.parse(file.notesJson()); } catch (e) { all = []; }
        if (JSON.stringify(all) !== JSON.stringify(noteList))
            noteList = all;
        var prompts = [];
        try { prompts = JSON.parse(file.promptsJson()); } catch (e) { prompts = []; }
        if (JSON.stringify(prompts) !== JSON.stringify(promptList))
            promptList = prompts;
        var here = tabs.length > 0 && !sheet.isConsts ? sheet.name : "";
        var map = {}, cards = [];
        if (here.length > 0) {
            var asked = prompts.find(function(p) { return p.target === here; });
            cards.push({kind: "note", target: here, text: noteTextFor(here)});
            cards.push({kind: "prompt", target: here, text: asked ? asked.text : ""});
        }
        for (var i = 0; i < all.length; i++) {
            var t = parseNote(all[i].target);
            if (!t || t.sheet !== here) continue;
            if (t.kind === "sheet") map["s"] = all[i].text;
            else if (t.kind === "column") map["c:" + t.col] = all[i].text;
            else if (t.kind === "row") map["r:" + t.row] = all[i].text;
            else if (t.kind === "cell") map["x:" + t.col + ":" + t.row] = all[i].text;
        }
        if (JSON.stringify(map) !== JSON.stringify(noteMap))
            noteMap = map;
        if (JSON.stringify(cards) !== JSON.stringify(noteCards))
            noteCards = cards;
        var keys = cards.map(cardKey);
        if (JSON.stringify(keys) !== JSON.stringify(noteCardKeys))
            noteCardKeys = keys;
    }
    // What the selection is, as something a note can be about: `{target}`.
    function selectionNoteTarget() {
        if (tabs.length === 0 || sheet.isConsts) return null;
        var n = sheet.name;
        if (selKind === "all") return {target: n};
        if (selKind === "column" && sheet.columns[selLeft])
            return {target: n + "." + sheet.columns[selLeft].name};
        if (selKind === "row") return {target: n + "[;" + selTop + "]"};
        var c = sheet.columns[curCol];
        return c ? {target: n + "[" + c.name + ";" + curRow + "]"} : null;
    }
    function saveNote(target, text, kind) {
        var problem = kind === "prompt" ? file.setPrompt(target, text) : file.setNote(target, text);
        if (problem.length > 0) notice = problem;
    }
    function pinNote() {
        var t = selectionNoteTarget();
        if (!t) return;
        notePin.target = t.target;
        notePin.x = Math.max(8, Math.min(cellMenu.x, win.width - notePin.width - 8));
        notePin.y = Math.max(8, Math.min(cellMenu.y, win.height - 240));
        notePin.open();
    }
    Timer { id: notesTimer; interval: 100; onTriggered: win.drawNotes() }
    onShowNotesChanged: notesTimer.restart()
    Connections {
        target: file
        function onRevisionChanged() { plotTimer.restart(); notesTimer.restart(); reportTimer.restart(); }
        function onThemeForegroundChanged() { plotTimer.restart(); reportTimer.restart(); }
    }
    // Take the source as it has been edited: one step to undo.
    function applySource() {
        if (showSource && sourceText.text !== file.sourceText())
            file.setSourceText(sourceText.text);
    }
    function viewSource(show) {
        applySource();
        showSource = show;
    }
    property string editSeed: ""
    property bool closeConfirmed: false
    property string pendingAction: ""
    property url pendingUrl

    function cellAt(row, col) {
        var r = sheet.paged ? pagedRow(row) : sheet.rows[row];
        return r && r[col] ? r[col] : null;
    }

    // A paged sheet -- a big table, or a sheet calculated from one -- is
    // not in the snapshot row by row: its rows are asked for a block at a
    // time as the grid reaches them, and the blocks last asked for kept.
    // The blocks are a plain object, not a property, so filling one in the
    // middle of drawing a row changes no binding; a reload empties them.
    readonly property int pageSize: 200
    readonly property int pagesKept: 50
    property var pages: ({})
    property var pageOrder: []
    function pagedRow(row) {
        if (row < 0 || row >= sheet.nrows)
            return null;
        var block = Math.floor(row / pageSize);
        var key = tab + ":" + block;
        var page = pages[key];
        if (page === undefined) {
            page = JSON.parse(file.rowsJson(tab, block * pageSize, pageSize));
            pages[key] = page;
            pageOrder.push(key);
            if (pageOrder.length > pagesKept)
                delete pages[pageOrder.shift()];
        }
        return page[row - block * pageSize];
    }

    function reload() {
        followHistory();
        var y = rowsView.contentY;
        // Any edit may renumber the columns that were cut.
        grabbed = null;
        cutHold.grab = null;
        // What was copied stays marked through an edit that says where it
        // went, and no other.
        if (!keepMark)
            marked = null;
        // Stay on the same sheet when another window adds or removes one.
        var name = sheet.name, consts = sheet.isConsts;
        var parsed = JSON.parse(file.snapshotJson());
        // Rows of a paged sheet asked for before this are of the file as
        // it was.
        pages = {};
        pageOrder = [];
        var list = [];
        for (var i = 0; i < parsed.sheets.length; i++) {
            parsed.sheets[i].isConsts = false;
            list.push(parsed.sheets[i]);
        }
        if (parsed.consts.length > 0) {
            var rows = [];
            var nreal = 0;
            for (var k = 0; k < parsed.consts.length; k++) {
                var c = parsed.consts[k];
                // The built-in ones come last, greyed and not edited.
                var b = !!c.builtin;
                if (!b)
                    nreal++;
                rows.push([
                    { d: c.name, s: c.name, e: "", x: "", n: false, f: false, b: b },
                    { d: c.source, s: c.source, e: c.error, x: "", n: false, f: !b, b: b },
                    { d: c.error ? "#ERROR" : c.display, s: c.source, e: c.error, x: c.exact, n: !!c.numeric && !c.error, f: false, b: b }
                ]);
            }
            // A file with no sheet and no constant of its own is empty still.
            if (nreal > 0 || parsed.sheets.length > 0)
            list.push({
                name: "Constants",
                isConsts: true,
                nreal: nreal,
                columns: [
                    { name: "Name", type: "", formula: "", computed: false, declared: false },
                    { name: "Expression", type: "", formula: "", computed: false, declared: false },
                    { name: "Value", type: "", formula: "", computed: true, declared: false, format: file.constFormat() }
                ],
                rows: rows,
                nrows: rows.length,
                paged: false
            });
        }
        snap = parsed;
        tabs = list;
        for (var t = 0; t < list.length; t++) {
            if (list[t].name === name && list[t].isConsts === consts) {
                tab = t;
                break;
            }
        }
        if (tab >= tabs.length)
            tab = Math.max(0, tabs.length - 1);
        measure();
        clampCursor();
        // Rows added or taken away start the list again at the top: it is
        // put back where it was.
        if (rowsView.contentY !== y)
            Qt.callLater(function() {
                rowsView.contentY = Math.max(0, Math.min(y, rowsView.contentHeight - rowsView.height));
            });
    }

    // Open a link from a cell: one with no scheme is a file beside the file.
    function openLink(link) {
        // `#Sheet[Column;3]` is a place in this file.
        if (link.startsWith("#")) {
            var target = link.slice(1);
            try { target = decodeURIComponent(target); } catch (e) {}
            // Later: the note the link is in may go with its sheet.
            Qt.callLater(goToTarget, target);
            return;
        }
        if (!/^[a-z][a-z0-9+.-]*:/i.test(link) && file.filePath.length > 0)
            link = "file://" + file.filePath.replace(/[^\/]*$/, "") + link;
        // A web page is shown beside the sheet; anything else is the system's.
        if (/^https?:/i.test(link)) {
            showPlot = false;
            previewUrl = link;
            return;
        }
        Qt.openUrlExternally(link);
    }

    // Show the sheet of a target written as a note's is, with the sheet,
    // column, row or cell it names selected.
    function goToTarget(target) {
        var t = parseNote(target);
        var index = -1;
        for (var i = 0; t && i < tabs.length; i++)
            if (!tabs[i].isConsts && tabs[i].name === t.sheet)
                index = i;
        var col = -1;
        if (index >= 0 && t.col.length > 0)
            col = tabs[index].columns.findIndex(function(c) { return c.name === t.col; });
        if (index < 0 || (t.col.length > 0 && col < 0) || t.row >= tabs[index].nrows) {
            notice = "there is no " + target + " in this file";
            return;
        }
        notePin.close();
        viewSource(false);
        if (index !== tab)
            switchTab(index);
        if (t.row >= 0 && isHidden(t.row)) {
            notice = target + " is filtered out";
            return;
        }
        if (col >= 0 && hiddenCols[col]) {
            notice = target + " is in a hidden column";
            return;
        }
        // After the place the tab was left at is put back.
        Qt.callLater(function() {
            if (t.kind === "sheet")
                selectAll();
            else if (t.kind === "column")
                selectLine(false, col, false);
            else if (t.kind === "row")
                selectLine(true, t.row, false);
            else
                selectCell(t.row, col, false);
        });
    }

    // The width a cell asks for: a cell holding newlines shows one line at a
    // time, so it is the longest of them, not the lines run together.
    // What a cell shows, as plain text: Markdown is measured as it is drawn,
    // so a link's address and the marks around bold or code take no room.
    function shownPlain(cell) {
        if (cell.h === undefined)
            return cell.d;
        return cell.h.replace(/<br\s*\/?>/gi, "\n").replace(/<[^>]*>/g, "")
            .replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, "\"")
            .replace(/&#0?39;/g, "'").replace(/&nbsp;/g, " ").replace(/&amp;/g, "&");
    }
    function lineWidth(text) {
        if (text.indexOf("\n") < 0)
            return text.length;
        var lines = text.split("\n");
        var longest = 0;
        for (var i = 0; i < lines.length; i++)
            longest = Math.max(longest, lines[i].length);
        return longest;
    }

    // The boxes that set a column, filter, type, unit and format, are all this
    // wide, the widest of them, and open the same way beside the columns: at
    // the head's top, on the right edge of the last column selected, and over
    // it by a pixel or two only, so that no column of the selection is hidden.
    // Where there is no room on the right, on the left of the first, over the
    // same pixels. They stay there as a column changes width, as it may on
    // Apply, until dragged away.
    readonly property int setPopupWidth: Math.min(Math.round(fontSize * 30), width - 16)
    function placeBeside(box, item) {
        var lap = 2;
        // Held as numbers: the head cells are made anew as the columns
        // change, and one held onto may be gone.
        var first = item.index;
        var last = first === selLeft && selRight > selLeft ? selRight : first;
        var onRight = true, held = 0;
        function place() {
            // Read so that the place follows the widths.
            var widths = win.colWidths;
            var a = headCells.itemAt(first), b = headCells.itemAt(last);
            if (a && b) {
                var own = a.width + b.width;
                held = onRight ? b.mapToItem(a, b.width - lap, 0).x
                    : Math.max(8 - a.mapToItem(null, 0, 0).x, lap - box.width);
            }
            return held;
        }
        onRight = item.mapToItem(null, place(), 0).x + box.width <= win.width - 8;
        box.x = Qt.binding(place);
        // Another Set panel already open: this one is cascaded below it, so
        // that every title bar stays in view, and no further across.
        var others = 0;
        for (var i = 0; i < metaPanels.length; i++) {
            var other = metaPanel(metaPanels[i]);
            if (other !== box && other.visible)
                others++;
        }
        box.y = others * 36;
        box.z = ++metaZ;
    }
    property int metaZ: 1
    property string chipRefocus: ""
    // The Set panels are put away by Escape, one at a time, or by a click
    // on the sheet, all at once: a click elsewhere, or a right click to
    // open another, leaves them open so that several can be open together.
    // A Set panel put away leaves the focus with another still open, the next
    // in order, so that Escape pressed again and again closes them all.
    function metaClosed() {
        for (var i = 0; i < metaPanels.length; i++) {
            var panel = metaPanel(metaPanels[i]);
            if (panel.visible) {
                panel.focusField();
                return;
            }
        }
        grid.forceActiveFocus();
    }
    // F7 steps round the plot areas: the plots, with the focus on their tabs;
    // then the settings of the plot, with the focus in them; then both put
    // away, and the focus back on the sheet. Esc steps back the same way.
    function stepPlotAreas() {
        if (!showPlot) {
            showPlotSettings = false;
            showPlot = true;
            Qt.callLater(function() { plotNav.forceActiveFocus(); });
        } else if (!showPlotSettings && !plotNav.activeFocus) {
            // The plots are already open, as after the footer's button: the
            // first press takes the focus to their tabs.
            plotNav.forceActiveFocus();
        } else if (!showPlotSettings) {
            showPlotSettings = true;
            Qt.callLater(focusSettings);
        } else {
            showPlotSettings = false;
            showPlot = false;
            grid.forceActiveFocus();
        }
    }
    // The keyboard in the settings. The controls that take it carry `navStop`;
    // the ones that share a parent are a section. Tab goes from section to
    // section, an arrow from control to control in one, and a text field
    // never takes a Tab as a character.
    function settingsGroups() {
        var groups = [], seen = [];
        function walk(node) {
            var kids = [];
            var a = node.children;
            for (var i = 0; i < a.length; i++)
                kids.push(a[i]);
            if (node.contentItem && node.contentItem !== node && node.contentItem.children) {
                var b = node.contentItem.children;
                for (var k = 0; k < b.length; k++)
                    kids.push(b[k]);
            }
            for (var m = 0; m < kids.length; m++) {
                var kid = kids[m];
                if (seen.indexOf(kid) >= 0)
                    continue;
                seen.push(kid);
                if (kid.navStop === true) {
                    if (kid.visible && kid.enabled) {
                        var last = groups.length > 0 ? groups[groups.length - 1] : null;
                        if (last && last.key === kid.parent)
                            last.items.push(kid);
                        else
                            groups.push({ key: kid.parent, items: [kid] });
                    }
                } else if (kid.visible) {
                    walk(kid);
                }
            }
        }
        walk(settingsColumn);
        return groups;
    }
    // The control with the focus, or the one that holds the text field that has it.
    function settingsFocused(groups) {
        var item = win.activeFocusItem;
        while (item && item.navStop !== true)
            item = item.parent;
        if (!item)
            return null;
        for (var g = 0; g < groups.length; g++) {
            var at = groups[g].items.indexOf(item);
            if (at >= 0)
                return { group: g, index: at, item: item };
        }
        return null;
    }
    function focusSetting(item) {
        item.forceActiveFocus();
        revealTimer.target = item;
        revealTimer.restart();
    }
    // Kept in view once the layout has settled, in any list it is in (the
    // kind tiles) and then in the settings.
    function revealSetting(item) {
        for (var p = item.parent; p && p !== settingsColumn; p = p.parent) {
            if (p.contentY !== undefined && p.contentItem) {
                var at = item.mapToItem(p.contentItem, 0, 0).y;
                if (at < p.contentY)
                    p.contentY = Math.max(0, at);
                else if (at + item.height > p.contentY + p.height)
                    p.contentY = at + item.height - p.height;
            }
        }
        var y = item.mapToItem(settingsColumn, 0, 0).y + settingsColumn.y;
        if (y < settingsFlick.contentY)
            settingsFlick.contentY = Math.max(0, y - 8);
        else if (y + item.height > settingsFlick.contentY + settingsFlick.height)
            settingsFlick.contentY = y + item.height - settingsFlick.height + 8;
    }
    Timer {
        id: revealTimer
        interval: 60
        property var target: null
        onTriggered: if (target && target.visible) win.revealSetting(target)
    }
    function settingsStep(dir) {
        var groups = settingsGroups();
        if (groups.length === 0)
            return;
        var at = settingsFocused(groups);
        var g = at ? (at.group + dir + groups.length) % groups.length : 0;
        var pick = groups[g].items[0];
        for (var i = 0; i < groups[g].items.length; i++) {
            if (groups[g].items[i].on === true) {
                pick = groups[g].items[i];
                break;
            }
        }
        focusSetting(pick);
    }
    function settingsArrow(key) {
        var groups = settingsGroups();
        var at = settingsFocused(groups);
        if (!at)
            return;
        var items = groups[at.group].items;
        var horizontal = key === Qt.Key_Left || key === Qt.Key_Right;
        if (horizontal) {
            var to = at.index + (key === Qt.Key_Right ? 1 : -1);
            if (to >= 0 && to < items.length)
                focusSetting(items[to]);
            return;
        }
        var up = key === Qt.Key_Up;
        var here = at.item.mapToItem(settingsColumn, 0, 0);
        var best = null, bestScore = 0;
        for (var i = 0; i < items.length; i++) {
            var there = items[i].mapToItem(settingsColumn, 0, 0);
            var dy = there.y - here.y;
            if (up ? dy > -4 : dy < 4)
                continue;
            var score = Math.abs(dy) * 1000 + Math.abs(there.x - here.x);
            if (!best || score < bestScore) {
                best = items[i];
                bestScore = score;
            }
        }
        if (best)
            focusSetting(best);
    }
    // The focus to the settings: on the kind the plot is, else the first that suits.
    function focusSettings() {
        var first = null;
        for (var i = 0; i < kindTiles.children.length; i++) {
            var tile = kindTiles.children[i];
            if (tile.navStop !== true)
                continue;
            if (tile.on) {
                focusSetting(tile);
                return;
            }
            if (!first)
                first = tile;
        }
        if (first)
            focusSetting(first);
        else
            settingsStep(1);
    }
    // Closes the Set panels and says which were open.
    function closeMeta() {
        var was = [];
        for (var i = 0; i < metaPanels.length; i++) {
            var panel = metaPanel(metaPanels[i]);
            if (panel.visible) {
                was.push(metaPanels[i]);
                panel.close();
            }
        }
        return was;
    }
    // Opens again, beside the selected column, the panels `closeMeta` found
    // open, so a click on another header carries it over to that column; only
    // when exactly one was open, and not if it does not take the new selection.
    function reopenMeta(was) {
        if (was.length !== 1)
            return;
        for (var i = 0; i < was.length; i++) {
            if (!metaAvailable(was[i]))
                continue;
            if (was[i] === "filter")
                columnPopup.openFor(selLeft, headCells.itemAt(selLeft));
            else
                pickFor(metaPanel(was[i]));
        }
    }

    // The type as the head shows it: `Mass[kg]` for a column of quantities
    // that has a unit, whether its cells are numbers or carry the unit too
    // (`v`); `[]` after the type where it has some other format.
    // A unit as the SI writes it, `m⋅s⁻¹`, from `m.s^-1`.
    function prettyUnit(u) {
        var sup = {"-": "\u207b", "0": "\u2070", "1": "\u00b9", "2": "\u00b2", "3": "\u00b3", "4": "\u2074",
                   "5": "\u2075", "6": "\u2076", "7": "\u2077", "8": "\u2078", "9": "\u2079"};
        return u.replace(/\^(-?\d+)/g, function (m, e) {
            return e.split("").map(function (c) { return sup[c]; }).join("");
        }).replace(/([^.])\.(?=[^.])/g, "$1\u22c5");
    }

    // The column whose head is under the pointer, or -1, and what the
    // message bar says of it: its type with its format written out, which
    // the head has no room for.
    property int hoverCol: -1
    readonly property string headTip: {
        var col = !sheet || sheet.isConsts ? null : sheet.columns[hoverCol];
        if (!col)
            return "";
        var type = col.type, format = col.format || col.unit || "";
        if (format)
            type = type + "[" + format + "]";
        return col.name + (type ? " : " + type : "");
    }

    function typeLabel(col) {
        // `general` is shown by its mark, `Decimal[·]`, `Mass[kg;·]`, the
        // `·` it puts after what it cuts; any other format as `[]`.
        var general = col.format === "general" || /;\s*general$/.test(col.format || "");
        // `Quantity` is long, and is set `Q` where it has a unit to show.
        if (isQuantityType(col.type) && col.unit)
            return (col.type === "Quantity" ? "Q" : col.type) + "["
                + (col.format && col.format.charAt(0) === "*" ? "*" : "") + prettyUnit(col.unit)
                + (general ? ";·" : "") + "]";
        return col.type + (general ? "[·]" : col.format ? "[]" : "");
    }

    // A rollup's key columns are one, the first, with each row's own name
    // stepped in by its level; the others are out of the way.
    readonly property int treeKeys: sheet && sheet.tree > 1 ? sheet.tree : 0
    function treeIndent(row) {
        if (treeKeys === 0)
            return 0;
        var level = sheet.rowStyles && sheet.rowStyles[row] ? (sheet.rowStyles[row] >> 2) & 7 : 0;
        return ((level > 0 ? Math.min(level, treeKeys) : treeKeys) - 1) * Math.round(fontSize * 1.1);
    }
    readonly property string treeTitle: {
        if (treeKeys === 0)
            return "";
        var names = [];
        for (var k = 0; k < treeKeys; k++)
            names.push(sheet.columns[k].name);
        return names.join("\u203A");
    }
    // The head columns with nothing in them, which show no type line.
    property var slimCols: []
    function measure() {
        var widths = [];
        var slim = [];
        var total = 0;
        var cols = sheet.columns;
        for (var c = 0; c < cols.length; c++) {
            // A heading's name is set larger, and a block's head has a caret.
            var chars = (c === 0 && treeKeys > 0 ? treeTitle.length : cols[c].name.length) * levelScale((cols[c].style >> 2) & 7)
                + colCaretShift(c) / metrics.averageCharacterWidth;
            // A paged sheet is measured by its first block of rows.
            var measured = sheet.paged ? Math.min(sheet.nrows, pageSize) : sheet.nrows;
            var filled = false;
            var ownFilled = false;
            for (var r = 0; r < measured; r++) {
                var cell = cellAt(r, shownColumn(c));
                var own = shownColumn(c) === c ? cell : cellAt(r, c);
                if (own && own.d.length > 0)
                    ownFilled = true;
                if (cell) {
                    // A heading's or a bold cell's text is set larger or wider.
                    var st = styleOf(cols[c], r, c);
                    var grow = levelScale((st >> 2) & 7) * ((st & 1) ? 1.1 : 1);
                    if (!(cell.c && cols[c].format === "fill"))
                        chars = Math.max(chars, lineWidth(shownPlain(cell)) * grow + (cell.c ? 2.5 : 0) + (c === 0 ? treeIndent(r) / metrics.averageCharacterWidth : 0));
                    if (cell.d.length > 0)
                        filled = true;
                }
            }
            var w = Math.round(Math.min(46, Math.max(7, chars + 2)) * metrics.averageCharacterWidth) + 14;
            // Never narrower than the type line beside the telltale: the
            // type, a mark before it (`:`, `=` or `=:`, with a little over)
            // where it is set or the column is a formula, and `[]` after it
            // where it has a format. A type is never cut off, so this is
            // what keeps it clear of the telltale, unless a width is set for
            // the column, which wins and cuts the type at its edge. It is set smaller, so a
            // short type such as `Integer` fits the width an empty column
            // has already.
            // A head column with nothing in it is as wide as its name, its
            // caret and the telltale: no type line, no room to spare.
            // Whether it is empty is its own cells' business: a closed head
            // shows its summary's values, which would make it wider and move
            // its caret from under the pointer, so only its width follows.
            var empty = !!colHeads[c] && !ownFilled;
            if (empty) {
                var shownW = filled ? w : 0;
                w = Math.ceil(cols[c].name.length * levelScale((cols[c].style >> 2) & 7) * metrics.averageCharacterWidth * 1.1)
                    + colCaretShift(c, true) + win.noteSize + 14;
                w = Math.max(w, shownW);
            } else if (cols[c].type.length > 0) {
                var marked = cols[c].declared || (cols[c].computed && !sheet.isConsts);
                var typeChars = typeLabel(cols[c]).length + (marked ? 3 : 0);
                var telltale = sheet.isConsts ? 0 : win.noteSize;
                w = Math.max(w, Math.ceil(typeChars * noteMetrics.averageCharacterWidth) + telltale + 14);
            }
            var set = cols[c].width;
            if (set)
                w = Math.round(set * metrics.averageCharacterWidth) + 14;
            if (hiddenCols[c])
                w = 0;
            widths.push(w);
            slim.push(empty);
            total += w;
        }
        slimCols = slim;
        colWidths = widths;
        totalWidth = total;
    }

    function clampCursor() {
        var maxRow = Math.max(0, sheet.nrows - 1);
        var maxCol = Math.max(0, sheet.columns.length - 1);
        curRow = Math.min(curRow, maxRow);
        anchorRow = Math.min(anchorRow, maxRow);
        curCol = Math.min(curCol, maxCol);
        anchorCol = Math.min(anchorCol, maxCol);
    }

    // Blocks: the rows and columns a heading level declares, from the
    // snapshot as [head, end, depth]. A block is folded to its head, and
    // which are folded is the grid's view alone, by sheet name and then the
    // head's number: `folds[name].rows` and `.cols`. A sheet with blocks is
    // not sorted or filtered; its rows shown are the ones folding leaves.
    readonly property var rowBlockList: sheet && sheet.rowBlocks ? sheet.rowBlocks : []
    readonly property var colBlockList: sheet && sheet.colBlocks ? sheet.colBlocks : []
    readonly property bool hasBlocks: rowBlockList.length > 0 || colBlockList.length > 0
    readonly property int caretStep: Math.round(fontSize * 1.0)
    property var folds: ({})
    property int foldRev: 0
    // The panes frozen, by sheet name: the rows above and the columns left of
    // the cell the freeze was made at stay in view as the rest scrolls. The
    // grid's view alone, like folding.
    property var freezes: ({})
    property int freezeRev: 0
    readonly property int frozenRows: {
        freezeRev;
        var f = sheet ? freezes[sheet.name] : null;
        if (!f || !f.rows)
            return 0;
        // Never more than half the room, or there would be nothing to scroll.
        return Math.min(f.rows, shownCount - 1, Math.max(0, Math.floor(rowsView.height / rowHeight / 2)));
    }
    readonly property int frozenCols: {
        freezeRev;
        colWidths;
        var f = sheet ? freezes[sheet.name] : null;
        if (!f || !f.cols)
            return 0;
        return Math.min(f.cols, sheet.columns.length - 1);
    }
    // Where the sheet comes to rest sideways beside frozen columns: each
    // puts the left of a column on the freeze boundary, the last column's
    // too, though that leaves nothing to its right. Empty with none frozen.
    readonly property var colStops: {
        if (frozenCols <= 0)
            return [];
        var stops = [0], x = 0;
        for (var c = frozenCols; c < sheet.columns.length - 1; c++) {
            x += colWidths[c] || 0;
            stops.push(x);
        }
        return stops;
    }
    // The first stop at or past `x`, going `on`, else the last at or before it.
    function stopNear(x, on) {
        var last = 0;
        for (var i = 0; i < colStops.length; i++) {
            if (on && colStops[i] >= x - 0.5)
                return colStops[i];
            if (colStops[i] <= x + 0.5)
                last = colStops[i];
        }
        return on ? colStops[colStops.length - 1] : last;
    }
    // Where it last rested, which says which way it has since gone.
    property real restX: 0
    // Once a sideways scroll is over, go on to a stop, the way it was going.
    function snapX() {
        if (hflick.moving || hbar.pressed || colDrag !== null || colSizing || editing)
            return;
        var to = colStops.length > 0 ? stopNear(hflick.contentX, hflick.contentX > restX)
            : Math.max(0, Math.min(hflick.contentX, hflick.contentWidth - hflick.width));
        restX = to;
        if (to !== hflick.contentX)
            hflick.contentX = to;
    }
    onColStopsChanged: Qt.callLater(snapX)
    onColDragChanged: Qt.callLater(snapX)
    // A column's edge is being dragged: its width follows the pointer, and
    // is written to the file only when let go.
    property bool colSizing: false
    onColSizingChanged: Qt.callLater(snapX)
    function previewColWidth(col, chars) {
        var widths = colWidths.slice();
        var w = Math.round(chars * metrics.averageCharacterWidth) + 14;
        totalWidth += w - widths[col];
        widths[col] = w;
        colWidths = widths;
    }
    // Width 0 is `auto`. A column among those selected takes them all.
    function sizeColumn(col, chars) {
        var among = selKind === "column" && col >= selLeft && col <= selRight;
        file.setColumnsWidth(tab, among ? selLeft : col, among ? selRight - selLeft + 1 : 1, chars);
        // An unchanged file brings no new snapshot to undo the preview.
        measure();
        grid.forceActiveFocus();
    }
    // The color of a margin that stays put as the sheet scrolls under it:
    // laid on the page, since the margins' own tints are see-through.
    function pinnedFill(pinned, tint) { return pinned ? Qt.tint(overColor, tint) : tint; }
    readonly property bool frozen: frozenRows > 0 || frozenCols > 0
    // Where the frozen columns end, from the left of the sheet.
    readonly property real frozenEdge: {
        var w = gutterWidth;
        for (var c = 0; c < frozenCols; c++)
            w += colWidths[c] || 0;
        return w;
    }
    // Freeze at the cell with the cursor: the rows above it and the columns
    // left of it; or let go, where something is frozen already.
    function toggleFreeze() {
        var all = JSON.parse(JSON.stringify(freezes));
        if (frozen || !(curRow > 0 || curCol > 0)) {
            delete all[sheet.name];
        } else {
            all[sheet.name] = { rows: posOf(curRow), cols: curCol };
        }
        freezes = all;
        freezeRev++;
        grid.forceActiveFocus();
    }
    // Columns the reader hid and widths the reader set, by sheet name and
    // then column name: `colView[name].hide` and `.width` (in characters).
    // The grid's view alone, like folding: the file is not touched.
    property var colView: ({})
    property int colViewRev: 0
    readonly property var widthChoices: [4, 6, 8, 10, 12, 16, 20, 24, 30, 40, 60, 80, 100, 130, 160]
    // The width, in characters, of a column that fills the sheet's view
    // beside the row numbers.
    function fullWidthChars() {
        return Math.max(4, Math.min(999, Math.floor((hflick.width - gutterWidth - 14) / metrics.averageCharacterWidth)));
    }
    function viewOf(kind, name) {
        colViewRev;
        var v = sheet ? colView[sheet.name] : null;
        return v && v[kind] ? v[kind][name] : undefined;
    }
    function setView(mutate) {
        var all = JSON.parse(JSON.stringify(colView));
        var v = all[sheet.name] || (all[sheet.name] = { width: {}, stack: [], stash: [] });
        if (!v.width) v.width = {};
        mutate(v);
        colView = all;
        colViewRev++;
    }
    // What the reader hid is kept as batches, so that it can be undone a
    // step at a time: each hide is a batch of column names and row numbers,
    // "show last" takes the latest off, "show all" takes everything off and
    // keeps it, and "hide again" puts that back.
    function viewState() {
        var v = colView[sheet.name];
        return v || { stack: [], stash: [] };
    }
    function setBatches(stack, stash) {
        setView(function(v) { v.stack = stack; v.stash = stash; });
        grid.forceActiveFocus();
    }
    function hideSelected() {
        if (!sheet.columns)
            return;
        var v = viewState();
        var batch = { cols: [], rows: [] };
        var r = revealed;
        if (r && r.sheet === sheet.name && r.kind === selKind
                && (r.kind === "row" ? (selTop === r.from && selBottom === r.to) : (selLeft === r.from && selRight === r.to))) {
            // The block a show selected: only what it had brought back.
            if (r.kind === "row")
                batch.rows = r.rows;
            else
                batch.cols = r.cols;
        } else if (selKind === "row") {
            for (var r = selTop; r <= selBottom; r++)
                batch.rows.push(r);
        } else {
            for (var c = selLeft; c <= selRight; c++)
                if (sheet.columns[c])
                    batch.cols.push(sheet.columns[c].name);
        }
        if (batch.cols.length + batch.rows.length === 0)
            return;
        // Hiding something new drops what "hide again" would have restored.
        setBatches((v.stack || []).concat([batch]), []);
    }
    // Every row of the sheet with nothing but its leftmost cell filled, and
    // every column with only empty cells, as one hide.
    // That includes the empty head column of a block of columns.
    function hideEmpty() {
        if (!sheet.columns || sheet.paged || sheet.nrows === 0)
            return;
        var v = viewState();
        var batch = { cols: [], rows: [] };
        var cols = sheet.columns.length;
        var filledCol = [];
        for (var r = 0; r < sheet.nrows; r++) {
            // A row with only its leftmost cell filled, a block's head that
            // names it and no more, is as good as empty.
            var any = false;
            for (var c = 0; c < cols; c++) {
                var cell = cellAt(r, c);
                if (cell && cell.d.length > 0) {
                    if (c > 0 || cols === 1)
                        any = true;
                    filledCol[c] = true;
                }
            }
            if (!any && !readerHidden.rows[r])
                batch.rows.push(r);
        }
        for (var k = 0; k < cols; k++)
            if (!filledCol[k] && !readerHidden.cols[sheet.columns[k].name])
                batch.cols.push(sheet.columns[k].name);
        if (batch.cols.length + batch.rows.length === 0)
            return;
        setBatches((v.stack || []).concat([batch]), []);
    }
    // What a show brought back stays selected, so that Hide takes it away
    // again: the selection is one block, so a disjoint set is selected as
    // the span from its first to its last, and `revealed` remembers which
    // of the span were the ones that had been hidden.
    property var revealed: null
    function reveal_(batches) {
        var cols = [], rows = [];
        for (var i = 0; i < batches.length; i++) {
            cols = cols.concat(batches[i].cols);
            rows = rows.concat(batches[i].rows);
        }
        revealed = null;
        if (cols.length > 0) {
            var idx = [];
            for (var c = 0; c < sheet.columns.length; c++)
                if (cols.indexOf(sheet.columns[c].name) >= 0)
                    idx.push(c);
            if (idx.length === 0)
                return;
            revealed = { sheet: sheet.name, kind: "column", cols: cols, from: idx[0], to: idx[idx.length - 1] };
            selectLine(false, idx[0], false);
            selectLine(false, idx[idx.length - 1], true);
        } else if (rows.length > 0) {
            rows.sort(function(x, y) { return x - y; });
            revealed = { sheet: sheet.name, kind: "row", rows: rows, from: rows[0], to: rows[rows.length - 1] };
            selectLine(true, rows[0], false);
            selectLine(true, rows[rows.length - 1], true);
        }
    }
    function showLast() {
        var v = viewState();
        var st = (v.stack || []).slice();
        var gone = st.pop();
        setBatches(st, v.stash || []);
        if (gone)
            reveal_([gone]);
    }
    function showAllHidden() {
        var v = viewState();
        if ((v.stack || []).length > 0) {
            setBatches([], v.stack);
            reveal_(v.stack);
        }
    }
    function hideAgain() {
        var v = viewState();
        if ((v.stash || []).length > 0)
            setBatches(v.stash, []);
    }
    // The columns (by name) and rows (by number) in force.
    readonly property var readerHidden: {
        colViewRev;
        var cols = {}, rows = {};
        var st = sheet ? (colView[sheet.name] || {}).stack || [] : [];
        for (var i = 0; i < st.length; i++) {
            for (var c = 0; c < st[i].cols.length; c++) cols[st[i].cols[c]] = true;
            for (var r = 0; r < st[i].rows.length; r++) rows[st[i].rows[r]] = true;
        }
        // Each row and column of the sheet counts once, however many hides
        // span it; one since deleted or renamed counts not at all.
        var n = Object.keys(rows).filter(function(r) { return +r < sheet.nrows; }).length;
        for (var k = 0; sheet && sheet.columns && k < sheet.columns.length; k++)
            if (cols[sheet.columns[k].name])
                n++;
        return { cols: cols, rows: rows, count: n };
    }
    readonly property int hiddenByReader: readerHidden.count
    readonly property bool canShowLast: ((colView[sheet.name] || {}).stack || []).length > 0 && colViewRev >= 0
    readonly property bool canHideAgain: ((colView[sheet.name] || {}).stash || []).length > 0 && colViewRev >= 0
    readonly property string readerRowList: Object.keys(readerHidden.rows).join(",")
    // A width is the length of a column's `---` in the file.
    function setWidth(chars) {
        if (canStyle && selKind !== "row")
            file.setColumnsWidth(tab, selLeft, selRight - selLeft + 1, chars);
        grid.forceActiveFocus();
    }
    readonly property int selWidth: canStyle && sheet.columns[selLeft] ? (sheet.columns[selLeft].width || 0) : 0

    // What a long text does at the edge of its column: spill over the empty
    // cells to its right (nothing said), `clip` or `wrap`, the format of a
    // text column. Per column only. A column with no type is offered it too,
    // and is made a `String` where it is set.
    function isText(col) {
        return !!col && (col.type === "String" || col.type === "Email" || col.type === "Url");
    }
    function flowOf(col) {
        return isText(col) && (col.format === "clip" || col.format === "wrap") ? col.format : "";
    }
    readonly property bool selTextCols: {
        if (!canStyle || selKind === "row" || !sheet.columns)
            return false;
        for (var c = selLeft; c <= selRight; c++)
            if (!sheet.columns[c] || (!isText(sheet.columns[c]) && sheet.columns[c].declared))
                return false;
        return true;
    }
    readonly property string selFlow: selTextCols ? flowOf(sheet.columns[selLeft]) : ""
    function setFlow(flow) {
        if (selTextCols) {
            // A column with no type yet is declared `String` first.
            var undo = file.undoMark();
            for (var c = selLeft; c <= selRight; c++)
                if (!sheet.columns[c].declared)
                    file.setColumnTypes(tab, c, 1, "String");
            var why = file.setColumnFormat(tab, selLeft, selRight - selLeft + 1, flow);
            file.joinSince(undo);
            if (why) {
                styleWarning = why;
                styleWarningTimer.restart();
            }
        }
        grid.forceActiveFocus();
    }
    // The width of the empty cells to the right of a cell, which its text
    // may spill over: up to the first that holds anything.
    function spillRoom(row, index) {
        var room = 0;
        for (var c = index + 1; c < colWidths.length; c++) {
            if ((colWidths[c] || 0) <= 0)
                continue;
            var cell = cellAt(shownRow(row), shownColumn(c));
            if (cell && (cell.d !== "" || cell.e))
                break;
            room += colWidths[c];
        }
        return room;
    }
    // Said in the footer, amber, when a style is asked of a block of cells.
    property string styleWarning: ""
    Timer {
        id: styleWarningTimer
        interval: 4000
        onTriggered: win.styleWarning = ""
    }
    function warnStyle() {
        warn("Styles may only be applied to whole columns or rows", 4000);
    }
    // Amber in the footer for `ms`.
    function warn(text, ms) {
        styleWarning = text;
        styleWarningTimer.interval = ms;
        styleWarningTimer.restart();
    }
    readonly property var rowHeads: headsOf(rowBlockList)
    readonly property var colHeads: headsOf(colBlockList)
    function headsOf(list) {
        var m = {};
        for (var i = 0; i < list.length; i++)
            m[list[i][0]] = list[i];
        return m;
    }
    function depthOf(list) {
        var d = 0;
        for (var i = 0; i < list.length; i++)
            d = Math.max(d, list[i][2] + 1);
        return d;
    }
    readonly property int rowCaretWidth: cornerNeed
    // The levels the corner offers, for rows and for columns each: down to
    // each depth, and every one open.
    readonly property int rowLevelCount: rowBlockList.length > 0 ? depthOf(rowBlockList) + 1 : 0
    readonly property int colLevelCount: colBlockList.length > 0 ? depthOf(colBlockList) + 1 : 0
    function isFolded(kind, head) {
        foldRev;
        var f = folds[sheet.name];
        return !!(f && f[kind] && f[kind][head]);
    }
    function setFolds(mutate) {
        var all = JSON.parse(JSON.stringify(folds));
        var f = all[sheet.name] || (all[sheet.name] = { rows: {}, cols: {} });
        mutate(f);
        folds = all;
        foldRev++;
    }
    // Open or close the block headed at `head`; `deep` does its blocks too.
    function toggleFold(kind, head, deep) {
        var list = kind === "rows" ? rowBlockList : colBlockList;
        var on = !isFolded(kind, head);
        setFolds(function(f) {
            f[kind][head] = on || undefined;
            if (!on)
                delete f[kind][head];
            if (!deep)
                return;
            for (var i = 0; i < list.length; i++)
                if (list[i][0] > head && list[i][1] <= (headsOf(list)[head] || [0, 0])[1]) {
                    if (on)
                        f[kind][list[i][0]] = true;
                    else
                        delete f[kind][list[i][0]];
                }
        });
        if (kind === "cols")
            curCol = shownCol(curCol, -1);
    }
    // Show the rows, or the columns, down to depth `n` of their blocks: the
    // blocks at depth n - 1 are closed, and every deeper one open. Rows and
    // columns are set apart.
    function showLevel(kind, n) {
        var list = kind === "rows" ? rowBlockList : colBlockList;
        setFolds(function(f) {
            f[kind] = {};
            for (var i = 0; i < list.length; i++)
                if (list[i][2] === n - 1)
                    f[kind][list[i][0]] = true;
        });
        if (kind === "cols")
            selectCell(curRow, shownCol(curCol, -1), false);
    }
    // Folds move with the rows or columns an edit adds or takes away.
    function shiftFolds(kind, at, delta) {
        if (delta === 0)
            return;
        setFolds(function(f) {
            var moved = {};
            for (var h in f[kind]) {
                var n = parseInt(h);
                if (delta > 0 && n >= at)
                    moved[n + delta] = true;
                else if (delta < 0 && n >= at - delta)
                    moved[n + delta] = true;
                else if (delta < 0 && n >= at)
                    continue;
                else
                    moved[n] = true;
            }
            f[kind] = moved;
        });
    }
    readonly property string foldedRowHeads: {
        foldRev;
        var heads = [];
        for (var i = 0; i < rowBlockList.length; i++)
            if (isFolded("rows", rowBlockList[i][0]))
                heads.push(rowBlockList[i][0]);
        return heads.join(",");
    }
    // The columns folded away, by number.
    readonly property var hiddenCols: {
        foldRev;
        colViewRev;
        var hidden = {};
        for (var u = 0; sheet && sheet.columns && u < sheet.columns.length; u++)
            if (readerHidden.cols[sheet.columns[u].name] || (u > 0 && u < treeKeys))
                hidden[u] = true;
        // A column inside a block of columns with nothing in it goes out of
        // the way by itself. A head stays, for it carries the block's caret,
        // and so does a summary column, and a paged sheet is not scanned.
        if (sheet && !sheet.paged && sheet.nrows > 0)
            for (var b = 0; b < colBlockList.length; b++)
                for (var e = colBlockList[b][0] + 1; e < colBlockList[b][1]; e++) {
                    if (colHeads[e] || hidden[e] || (sheet.colOwners && sheet.colOwners[e] >= 0 && summaryColumn(e)))
                        continue;
                    var any = false;
                    for (var rr = 0; rr < sheet.nrows && !any; rr++) {
                        var ce = cellAt(rr, e);
                        any = !!ce && ce.d.length > 0;
                    }
                    if (!any)
                        hidden[e] = true;
                }
        for (var i = 0; i < colBlockList.length; i++)
            if (isFolded("cols", colBlockList[i][0]))
                for (var c = colBlockList[i][0] + 1; c < colBlockList[i][1]; c++) {
                    // A summary column of one around this block stays. Its own
                    // are shown by its head, or where the reader hid the head,
                    // as themselves.
                    var o = sheet.colOwners ? sheet.colOwners[c] : -1;
                    var headless = !!readerHidden.cols[sheet.columns[colBlockList[i][0]].name];
                    if (!(o >= 0 && (o < colBlockList[i][0] || (headless && o === colBlockList[i][0]))))
                        hidden[c] = true;
                }
        return hidden;
    }
    function summaryColumn(c) {
        return !!sheet.columns[c] && ((sheet.columns[c].style >> 5) & 1) === 1;
    }
    onHiddenColsChanged: measure()
    onColViewRevChanged: measure()
    // A closed block's head shows the values of its first summary row or
    // column, so the closed sheet reads as its totals. By head: where it is.
    readonly property var rowFirstSum: firstSummaries(sheet ? sheet.rowOwners : null)
    readonly property var colFirstSum: firstSummaries(sheet ? sheet.colOwners : null)
    function firstSummaries(owners) {
        var m = {};
        for (var i = 0; owners && i < owners.length; i++)
            if (owners[i] >= 0 && m[owners[i]] === undefined)
                m[owners[i]] = i;
        return m;
    }
    function shownRow(row) {
        foldRev;
        return rowHeads[row] && isFolded("rows", row) && rowFirstSum[row] !== undefined ? rowFirstSum[row] : row;
    }
    function shownColumn(col) {
        foldRev;
        return colHeads[col] && isFolded("cols", col) && colFirstSum[col] !== undefined ? colFirstSum[col] : col;
    }
    // The nearest column showing from `col`, looking in `dir` first.
    function shownCol(col, dir) {
        var last = sheet.columns.length - 1;
        col = Math.max(0, Math.min(last, col));
        for (var c = col; c >= 0 && c <= last; c += dir === 0 ? 1 : dir)
            if (!hiddenCols[c])
                return c;
        for (var d = col; d >= 0 && d <= last; d -= dir === 0 ? 1 : dir)
            if (!hiddenCols[d])
                return d;
        return col;
    }
    // The last row of each block that shows, and the last column: where a
    // block's edge is drawn, a fatter gridline. A closed block ends at its head.
    readonly property var rowEnds: edgesOf(rowBlockList, function(r) { return isHidden(r); })
    readonly property var colEnds: edgesOf(colBlockList, function(c) { return !!hiddenCols[c]; })
    // Where the reader hid something, a double line: by the last column or
    // row still showing before it.
    readonly property var colSeams: {
        var m = {};
        if (!sheet || !sheet.columns)
            return m;
        for (var h = 0; h < sheet.columns.length; h++)
            if (readerHidden.cols[sheet.columns[h].name]) {
                var c = h - 1;
                while (c >= 0 && hiddenCols[c])
                    c--;
                if (c >= 0)
                    m[c] = true;
                else
                    m.lead = true;
            }
        return m;
    }
    // Each block of rows is a box: for each row showing, the depths of the
    // blocks it is inside (`c`), those that open at it (`t`) and those that
    // close at it (`b`).
    readonly property var boxRows: {
        foldRev;
        filterShown;
        var m = {};
        for (var i = 0; i < rowBlockList.length; i++) {
            var head = rowBlockList[i][0], depth = rowBlockList[i][2];
            // Two levels of boxes at most: deeper ones are not drawn.
            if (depth > 1)
                continue;
            var last = rowBlockList[i][1] - 1;
            // The summary of the block around this one ends where this one's
            // run ends, but belongs to that one.
            var rs = sheet.rowStyles || [];
            var headLevel = rs[head] ? (rs[head] >> 2) & 7 : 0;
            while (last > head && (isHidden(last)
                    || (depth > 0 && rs[last] && ((rs[last] >> 5) & 1) && ((rs[last] >> 2) & 7) < headLevel)))
                last--;
            if (isHidden(head))
                continue;
            for (var r = head; r <= last; r++) {
                if (isHidden(r))
                    continue;
                var e = m[r] || (m[r] = { c: [], t: [], b: [] });
                e.c.push(depth);
                if (r === head)
                    e.t.push(depth);
                if (r === last)
                    e.b.push(depth);
            }
            // The line under a block is also the top of the row after it, so
            // that it reads as clearly as the one above the next block.
            var after = last + 1;
            while (after < sheet.nrows && isHidden(after))
                after++;
            if (after < sheet.nrows && depth > 0) {
                var n = m[after] || (m[after] = { c: [], t: [], b: [] });
                n.t.push(depth);
            }
        }
        return m;
    }
    // The same for blocks of columns: for each column showing, the depths
    // of the blocks that open at it (`l`) and close at it (`r`).
    readonly property var boxCols: {
        foldRev;
        colViewRev;
        var m = {};
        var cs = sheet && sheet.columns ? sheet.columns : [];
        for (var i = 0; i < colBlockList.length; i++) {
            var head = colBlockList[i][0], depth = colBlockList[i][2];
            if (depth > 1 || hiddenCols[head])
                continue;
            var last = colBlockList[i][1] - 1;
            var headLevel = cs[head] ? (cs[head].style >> 2) & 7 : 0;
            // The summary column of the block around this one closes that one.
            while (last > head && (hiddenCols[last]
                    || (depth > 0 && cs[last] && ((cs[last].style >> 5) & 1) && ((cs[last].style >> 2) & 7) < headLevel)))
                last--;
            var a = m[head] || (m[head] = { l: [], r: [] });
            a.l.push(depth);
            var b = m[last] || (m[last] = { l: [], r: [] });
            b.r.push(depth);
        }
        return m;
    }
    readonly property int lastCol: {
        var c = sheet && sheet.columns ? sheet.columns.length - 1 : 0;
        while (c > 0 && hiddenCols[c])
            c--;
        return c;
    }
    // The first column and row showing, where something hidden before them
    // is told by a double line on their top or left edge.
    readonly property int firstCol: {
        var c = 0;
        while (sheet && sheet.columns && c < sheet.columns.length - 1 && hiddenCols[c])
            c++;
        return c;
    }
    readonly property int firstRow: {
        filterShown;
        var r = 0;
        while (sheet && r < sheet.nrows - 1 && isHidden(r))
            r++;
        return r;
    }
    readonly property var rowSeams: {
        var m = {};
        filterShown;
        for (var key in readerHidden.rows) {
            var r = parseInt(key) - 1;
            while (r >= 0 && isHidden(r))
                r--;
            if (r >= 0)
                m[r] = true;
            else
                m.lead = true;
        }
        return m;
    }
    function edgesOf(list, hidden) {
        foldRev;
        var m = {};
        for (var i = 0; i < list.length; i++) {
            // Only the outermost blocks are ruled off: inside one, the
            // subtotals of its blocks run on together.
            if (list[i][2] > 0)
                continue;
            var r = list[i][1] - 1;
            while (r > list[i][0] && hidden(r))
                r--;
            m[r] = true;
        }
        return m;
    }
    readonly property color blockLineColor: Qt.rgba(textColor.r, textColor.g, textColor.b, 0.4)
    // A head column with nothing in it is not indented by its depth: the
    // columns beside it already show the nesting, and the indent only
    // widens the deeper ones.
    function colDepth(col) {
        var b = colHeads[col];
        return b && !slimCols[col] ? b[2] : 0;
    }
    function colCaretShift(col, slim) {
        var b = colHeads[col];
        return b ? ((slim || slimCols[col] ? 0 : b[2]) + 1) * caretStep + 2 : 0;
    }

    // The filters in force, by sheet and then column name: each column's
    // expression, in which `*` is the cell (filter-by-expression D160). A
    // filter is a view of the sheet and nothing more -- it hides rows in
    // the grid, and the file, a save and an export all still hold every
    // row -- where a sort rearranges the rows in the file.
    property var filters: ({})
    property int filterRev: 0
    // The filters as they last worked: one that fails when it is applied
    // gives way to these, and says why.
    property var goodFilters: ({})
    // How many rows the grid lists while a filter is in force, and -1 while
    // every row shows. The document works out which, once for each change
    // of the sheet or the filter, and keeps them: a big table's are
    // millions, too many to bring here, so the grid asks it for the row at
    // a place and the place of a row. A new object each time, so that what
    // reads it follows every change of the filter, not only of the count.
    //
    // A big table's filter is worked out on a worker, so that the window
    // goes on answering the desktop: `filterRows` then says -3, the rows
    // shown stay as they were, and `filtered` brings the count.
    property var filterShown: ({ count: -1 })
    property bool filterPending: false
    // Makes each answer differ from the last: QML takes two objects of the
    // same contents to be no change, and the rows would stay as they were.
    property int filterSerial: 0
    // The filter as Rust is given it, and everything that changes what it
    // shows: the sheet, its filters, and the file's every revision.
    property string filterSpec: ""
    function computeFilterSpec() {
        var f = filters[sheet.name];
        var parts = [];
        if (f && !sheet.isConsts)
            for (var name in f)
                if (f[name] && f[name].length > 0)
                    parts.push(name + "\u001f" + f[name]);
        return parts.join("\u001e");
    }
    // Updated on change rather than bound, so that a refresh which bumps
    // filterRev while the sheet is being replaced cannot loop.
    function updateFilterSpec() {
        var spec = computeFilterSpec();
        if (spec !== filterSpec)
            filterSpec = spec;
    }
    onFilterRevChanged: updateFilterSpec()
    onFiltersChanged: updateFilterSpec()
    readonly property string filterKey: tab + "\u001d" + filterSpec + "\u001d" + file.revision
        + "\u001d" + (hasBlocks ? "b" + foldedRowHeads : "") + "\u001d" + readerRowList
    onFilterKeyChanged: runFilter()
    function runFilter() {
        file.hideRows(tab, readerRowList);
        // A sheet with blocks shows the rows its folds leave, and no filter.
        if (hasBlocks) {
            filterPending = false;
            filterShown = { count: file.foldRows(tab, foldedRowHeads), serial: ++filterSerial };
            return;
        }
        var count = file.filterRows(tab, filterSpec);
        filterPending = count === -3;
        if (!filterPending)
            filterShown = { count: count, serial: ++filterSerial };
    }
    Connections {
        target: file
        function onSummarized(asked, text) {
            if (asked === win.summaryAsked)
                win.selSummary = text;
        }
        function onFiltered(count) {
            win.filterPending = false;
            win.filterShown = { count: count, serial: ++filterSerial };
        }
        function onSorted(col, descending, problem) {
            if (problem.length > 0)
                win.notice = problem;
            else
                win.noteSort(col, descending);
        }
    }
    onFilterShownChanged: {
        if (filterShown.count === -2) {
            notice = file.filterProblem();
            filters = JSON.parse(JSON.stringify(goodFilters));
            filterRev++;
            file.retractFilters();
        } else {
            goodFilters = JSON.parse(JSON.stringify(filters));
        }
    }
    readonly property int shownCount: filterShown.count < 0 ? sheet.nrows : filterShown.count
    function isHidden(row) {
        return filterShown.count >= 0 && file.posOf(row) < 0;
    }
    // The place of a row in the list, and the row at a place in it.
    function posOf(row) {
        return filterShown.count < 0 ? row : Math.max(0, file.posOf(row));
    }
    function rowAt(pos) {
        return filterShown.count < 0 ? pos : file.rowAt(pos);
    }
    // The row drawn at `y` down the list, the nearest one past either end.
    function rowAtY(y) {
        if (shownCount === 0)
            return 0;
        return rowAt(placeAtY(y));
    }

    // Rows are `rowHeight` high, except in a sheet with a `String[wrap]`
    // column, where a row is as tall as its longest wrapped text needs. Then
    // `rowTops` holds where each place starts, and one past the last its end;
    // otherwise it is null and a place is a multiplication, which a table of
    // millions of rows needs. A paged sheet, or one of more than 3000 rows,
    // does not wrap: its long text stays on one line.
    readonly property var wrapCols: {
        var out = [];
        if (sheet.paged || !sheet.columns)
            return out;
        for (var c = 0; c < sheet.columns.length; c++)
            if (flowOf(sheet.columns[c]) === "wrap")
                out.push(c);
        return out;
    }
    property var rowTops: null
    // Measuring text lays it out, so it is done in a timer, once, after what
    // it depends on has changed, and not in a binding that would read the
    // measurer it is changing.
    Timer {
        id: wrapTimer
        interval: 0
        onTriggered: win.rowTops = win.wrapCols.length === 0 || win.shownCount > 3000 ? null : win.wrapTops()
    }
    onWrapColsChanged: wrapTimer.restart()
    onSheetChanged: { wrapTimer.restart(); updateFilterSpec(); notesTimer.restart(); }
    onShownCountChanged: wrapTimer.restart()
    onColWidthsChanged: wrapTimer.restart()
    function wrapTops() {
        var n = shownCount, tops = new Array(n + 1), y = 0;
        for (var p = 0; p < n; p++) {
            tops[p] = y;
            var h = rowHeight, r = shownRow(rowAt(p));
            for (var k = 0; k < wrapCols.length; k++) {
                var c = wrapCols[k], w = (colWidths[c] || 0) - 14;
                var cell = w > 0 ? cellAt(r, shownColumn(c)) : null;
                if (!cell || cell.n || !cell.d)
                    continue;
                measurer.width = w;
                measurer.text = cell.d;
                h = Math.max(h, measurer.contentHeight + 8);
            }
            y += h;
        }
        tops[n] = y;
        return tops;
    }
    Text {
        id: measurer
        visible: false
        wrapMode: Text.Wrap
        textFormat: Text.PlainText
        font.family: win.font.family
        font.features: win.font.features
        font.pixelSize: win.fontSize
    }
    // Where place `pos` starts, how tall it is, and the place at `y`.
    function topOf(pos) {
        // `rowTops` can be a step behind `shownCount` for a moment, after rows
        // were hidden or a block closed: then a place is where an even grid
        // would have it, never undefined.
        var at = rowTops ? rowTops[Math.max(0, Math.min(pos, shownCount))] : undefined;
        return at === undefined ? pos * rowHeight : at;
    }
    function heightOf(pos) {
        var h = rowTops && pos >= 0 && pos < shownCount ? rowTops[pos + 1] - rowTops[pos] : rowHeight;
        return isNaN(h) ? rowHeight : h;
    }
    function placeAtY(y) {
        if (!rowTops)
            return Math.max(0, Math.min(shownCount - 1, Math.floor(y / rowHeight)));
        var lo = 0, hi = Math.max(0, shownCount - 1);
        while (lo < hi) {
            var mid = (lo + hi + 1) >> 1;
            if (rowTops[mid] <= y)
                lo = mid;
            else
                hi = mid - 1;
        }
        return lo;
    }
    function filtered(col) {
        return filterOf(col).length > 0;
    }
    // The expression column `col` is filtered by, or "".
    function filterOf(col) {
        filterRev;
        var f = filters[sheet.name];
        var expr = f && sheet.columns[col] ? f[sheet.columns[col].name] : "";
        return typeof expr === "string" ? expr.trim() : "";
    }
    function setFilter(col, expr) {
        var all = JSON.parse(JSON.stringify(filters));
        var f = all[sheet.name] || {};
        f[sheet.columns[col].name] = expr.trim();
        all[sheet.name] = f;
        busy("Filtering\u2026", function() {
            filters = all;
            filterRev++;
            file.setFilters(JSON.stringify(all));
        });
    }
    // What each sheet has been sorted by: every column, whose telltale
    // stays solid, and the last one and which way, which is the order the
    // rows are in and so the one that shows a caret. Every sort is a step
    // to undo -- of a sheet's own rows, of a calculated one, or of a table,
    // whose order is the grid's alone -- so each is kept with the number of
    // steps to undo it left: it is in force while there are at least that
    // many, and goes and comes back with the step. An edit made after an
    // undo drops the steps it was undone past, and the sorts with them. All
    // of it is forgotten with the file, as a filter is.
    property var sortLog: []
    property int undoDepth: 0
    property int editCount: 0
    property int sortRev: 0
    function sortState(name) {
        sortRev;
        var state = null;
        for (var i = 0; i < sortLog.length; i++) {
            var e = sortLog[i];
            if (e.sheet !== name || e.mark > undoDepth)
                continue;
            if (state === null)
                state = { done: {} };
            state.col = e.col;
            state.desc = e.desc;
            state.done[e.col] = true;
        }
        return state;
    }
    function sortedAs(col) {
        var st = sortState(sheet.name);
        if (!st || !sheet.columns[col] || st.col !== sheet.columns[col].name)
            return "";
        return st.desc ? "desc" : "asc";
    }
    function wasSorted(col) {
        var st = sortState(sheet.name);
        return !!st && !!sheet.columns[col] && st.done[sheet.columns[col].name] === true;
    }
    // The steps to undo there were when the sort last asked for began.
    property int sortMark: -1
    function noteSort(col, desc) {
        // A column already in the order asked for is left as it is, with no
        // step to undo; so there is nothing for an undo to take the caret
        // back with, and it is not lit.
        if (file.undoMark() === sortMark)
            return;
        var name = sheet.columns[col].name;
        sortLog = sortLog.concat([{ mark: file.undoMark(), sheet: sheet.name, col: name, desc: desc }]);
        sortRev++;
    }
    // Keep up with the history after each change of the file: an undo or a
    // redo moves the depth, and an edit also drops what was undone past.
    function followHistory() {
        var depth = file.undoMark(), edits = file.editCount();
        if (edits !== editCount) {
            var kept = [];
            for (var i = 0; i < sortLog.length; i++)
                if (sortLog[i].mark < depth)
                    kept.push(sortLog[i]);
            sortLog = kept;
        }
        undoDepth = depth;
        editCount = edits;
        sortRev++;
        // An undo or a redo brings the filters of its step back with it.
        var kept = file.filtersState();
        if ((kept === "" ? "{}" : kept) !== JSON.stringify(filters)) {
            filters = kept === "" ? ({}) : JSON.parse(kept);
            goodFilters = JSON.parse(JSON.stringify(filters));
            filterRev++;
        }
    }

    // The nearest row that is shown, going `dir` from `row` and then the
    // other way if there is none.
    function shownFrom(row, dir) {
        var last = sheet.nrows - 1;
        for (var r = row; r >= 0 && r <= last; r += dir)
            if (!isHidden(r))
                return r;
        for (r = row; r >= 0 && r <= last; r -= dir)
            if (!isHidden(r))
                return r;
        return row;
    }
    // Whether more than one row is selected and a hidden one is among them:
    // what is done to the selection would be done to rows nobody can see.
    function selectionHidesRows() {
        if (filterShown.count < 0 || selTop === selBottom)
            return false;
        return file.hidesBetween(selTop, selBottom);
    }

    function selectCell(row, col, extend) {
        if (sheet.nrows === 0 || sheet.columns.length === 0)
            return;
        if (!extend) {
            extraLines = [];
            byRow = false;
            byCol = false;
        }
        row = Math.max(0, Math.min(sheet.nrows - 1, row));
        curRow = isHidden(row) ? shownFrom(row, row >= curRow ? 1 : -1) : row;
        curCol = Math.max(0, Math.min(sheet.columns.length - 1, col));
        if (hiddenCols[curCol])
            curCol = shownCol(curCol, col >= curCol ? 1 : -1);
        if (!extend) {
            anchorRow = curRow;
            anchorCol = curCol;
        }
        reveal();
    }

    // Select whole rows up to row `index`, or whole columns up to column
    // `index`, from where the selection was if it is to `extend`. The cursor
    // waits in the first cell.
    function selectLine(rows, index, extend) {
        if (!extend)
            extraLines = [];
        var maxRow = Math.max(0, sheet.nrows - 1);
        var maxCol = Math.max(0, sheet.columns.length - 1);
        byRow = rows;
        byCol = !rows;
        if (rows) {
            curRow = Math.max(0, Math.min(maxRow, index));
            curCol = 0;
            anchorCol = maxCol;
            if (!extend)
                anchorRow = curRow;
        } else {
            curCol = Math.max(0, Math.min(maxCol, index));
            curRow = 0;
            anchorRow = maxRow;
            if (!extend)
                anchorCol = curCol;
        }
        reveal();
    }

    // Go one way with an arrow key: by `dRow` rows or `dCol` columns, or to
    // the end with `ctrl`. Left of the first column are the row numbers, and
    // above the first row the column headers: there the whole row or column
    // is selected, and goes up and down or left and right as a whole; past
    // those is the corner, which is the whole sheet. While
    // some are picked up the arrows go no other way: what they choose is
    // where to put them down, not a cell.
    function arrow(dRow, dCol, ctrl, extend) {
        var vertical = dRow !== 0;
        var d = vertical ? dRow : dCol;
        var max = Math.max(0, (vertical ? sheet.nrows : sheet.columns.length) - 1);
        var cur = vertical ? curRow : curCol;
        var to = ctrl ? (d < 0 ? 0 : max) : cur + d;
        if (vertical ? selKind === "row" : selKind === "column") {
            // Past the first of the numbers or the headers is the corner.
            if (d < 0 && cur === 0 && !ctrl && !extend && !grabbedHere)
                selectAll();
            else
                selectLine(vertical, to, extend);
        } else if (selKind === "all") {
            // Off the corner, to the numbers below it or the headers beside.
            if (d > 0)
                selectLine(vertical, 0, false);
        } else if (selKind === "row" || selKind === "column") {
            // Back in from the numbers or the headers.
            if (d > 0 && !grabbedHere)
                selectCell(vertical ? (ctrl ? max : 0) : curRow, vertical ? curCol : (ctrl ? max : 0), false);
        } else if (selKind === "cells" || !grabbedHere) {
            if (d < 0 && cur === 0 && !ctrl && !extend && selKind === "cells" && !sheet.isConsts)
                selectLine(!vertical, vertical ? curCol : curRow, false);
            else
                selectCell(vertical ? to : curRow, vertical ? curCol : to, extend);
        }
    }

    // Select the whole sheet: the cursor waits in the first cell.
    function selectAll() {
        extraLines = [];
        byRow = false;
        byCol = false;
        anchorRow = Math.max(0, sheet.nrows - 1);
        anchorCol = Math.max(0, sheet.columns.length - 1);
        curRow = 0;
        curCol = 0;
    }

    // Let go of the selection, and of anything cut or copied: one cell is
    // left, where the cursor is.
    function deselect() {
        unmark();
        extraLines = [];
        byRow = false;
        byCol = false;
        anchorRow = curRow;
        anchorCol = curCol;
    }

    // Let go of anything cut or copied, and leave the selection.
    function unmark() {
        cutHold.copy = null;
        grabbed = null;
        cutHold.grab = null;
        marked = null;
        movedOnce = false;
        file.forgetCut();
        notice = "";
    }

    function reveal() {
        revealAt(curRow, curCol);
    }

    // Scroll the rows just far enough to show place `pos` whole. Every row
    // is `rowHeight` high, so where a place is is a multiplication; a
    // ListView's own positionViewAtIndex lays rows out on its way there,
    // which on a table of millions of rows takes seconds.
    function showPlace(pos) {
        if (pos < 0)
            return;
        // A row under the frozen ones is not in view.
        if (pos < frozenRows)
            return;
        var top = rowsView.originY + topOf(pos);
        var bottom = top + heightOf(pos);
        var y = rowsView.contentY;
        if (top < y + topOf(frozenRows))
            y = top - topOf(frozenRows);
        else if (bottom > y + rowsView.height)
            y = bottom - rowsView.height;
        if (y !== rowsView.contentY)
            rowsView.contentY = y;
    }

    function revealAt(row, col) {
        showPlace(posOf(row));
        var x = gutterWidth;
        for (var c = 0; c < col; c++)
            x += colWidths[c];
        var w = colWidths[col] || 0;
        if (col < frozenCols)
            return;
        var pin = 0;
        for (var p = 0; p < frozenCols; p++)
            pin += colWidths[p] || 0;
        if (x - gutterWidth < hflick.contentX + pin)
            hflick.contentX = x - gutterWidth - pin;
        else if (x + w > hflick.contentX + hflick.width) {
            var to = x + w - hflick.width;
            // On to a stop, though not past the column's own.
            if (colStops.length > 0)
                to = Math.min(stopNear(to, true), x - gutterWidth - pin);
            hflick.contentX = to;
        }
    }

    // Where each sheet was left, by its name, to come back to: the cursor,
    // the selection and how far it was scrolled.
    property var places: ({})
    function placeKey(t) {
        return tabs[t].isConsts ? "" : tabs[t].name;
    }

    function switchTab(index) {
        if (index < 0 || index >= tabs.length)
            return;
        commitEditing();
        // Not when the sheet here is no longer the one that was left, as
        // after a delete: then `index` is this tab.
        if (index !== tab && tab < tabs.length)
            places[placeKey(tab)] = {
                curRow: curRow, curCol: curCol, anchorRow: anchorRow, anchorCol: anchorCol,
                byRow: byRow, byCol: byCol, x: hflick.contentX, y: rowsView.contentY
            };
        tab = index;
        extraLines = [];
        var p = places[placeKey(index)];
        curRow = p ? p.curRow : 0;
        curCol = p ? p.curCol : 0;
        anchorRow = p ? p.anchorRow : 0;
        anchorCol = p ? p.anchorCol : 0;
        byRow = p ? p.byRow : false;
        byCol = p ? p.byCol : false;
        measure();
        clampCursor();
        hflick.contentX = 0;
        rowsView.positionViewAtBeginning();
        if (p)
            Qt.callLater(function() {
                hflick.contentX = Math.max(0, Math.min(p.x, hflick.contentWidth - hflick.width));
                rowsView.contentY = Math.max(0, Math.min(p.y, rowsView.contentHeight - rowsView.height));
            });
        grid.forceActiveFocus();
    }

    // ---- editing -----------------------------------------------------------

    // Why the selected cells take no edit, or "": the data of a view is its
    // file's, and a calculated sheet has no cell of its own. A formula
    // column appended to a view, a decorator, takes its formula as any
    // other does, so a selection of those alone is free to edit.
    function readOnlyWhy() {
        var why = sheet.why || "";
        if (why.length === 0 || sheet.isConsts)
            return "";
        if (sheet.view)
            return why;
        for (var c = selLeft; c <= selRight; c++) {
            var column = sheet.columns[c];
            if (!column || !column.computed)
                return why;
        }
        return "";
    }

    // Refuse an edit of read-only cells before it is begun, and say why in
    // the status bar. True if it was refused.
    function refusedEdit() {
        var why = readOnlyWhy();
        if (why.length === 0)
            return false;
        file.status = why;
        // The same words again would not light the bar a second time, so
        // each refusal asks for it.
        refusalRev++;
        return true;
    }
    property int refusalRev: 0

    // Omarchy's theme and color picker, where there are those.
    readonly property bool omarchy: file.omarchyAvailable()
    readonly property bool canPickColor: omarchy && file.canPickColor()
    // A color is being picked from the screen.
    property bool colorPicking: false
    function pickScreenColor() {
        if (colorPicking || !canPickColor)
            return;
        colorPicking = true;
        file.status = "Click a color anywhere on the screen, or Esc to give up";
        file.pickColor();
    }
    // A color picked goes on the clipboard, and into the cells selected.
    function colorPicked(hex, problem) {
        colorPicking = false;
        if (problem.length > 0) {
            file.status = problem;
            return;
        }
        if (hex.length === 0) {
            file.status = "";
            return;
        }
        clipboard.put(hex);
        var cells = (selBottom - selTop + 1) * (selRight - selLeft + 1);
        if (!canStyle || sheet.isConsts || selKind !== "cells" || disjoint || cells > 1000
                || readOnlyWhy().length > 0) {
            file.status = "Picked " + hex + ", on the clipboard";
            return;
        }
        var mark = file.undoMark();
        for (var r = selTop; r <= selBottom; r++)
            for (var c = selLeft; c <= selRight; c++)
                writeCell(r, c, hex);
        file.joinSince(mark);
        file.status = "Picked " + hex;
    }
    // The theme in use, as a new sheet after this one.
    function loadOmarchyTheme() {
        var at = tab + 1;
        var problem = file.loadOmarchyTheme(at);
        if (problem.length > 0) {
            file.status = problem;
            return;
        }
        switchTab(Math.min(at, snap.sheets.length - 1));
        file.status = "Loaded the theme in use: change a Tint, then Apply as theme";
    }
    function askApplyTheme() {
        themeName.text = file.suggestedThemeName();
        themeDialog.open();
    }
    function themeApplied(name, problem, notes) {
        file.status = problem.length > 0 ? problem
            : "Theme " + name + " in use" + (notes.length > 0 ? ". " + notes : "");
    }
    Connections {
        target: file
        function onColorPicked(hex, problem) { win.colorPicked(hex, problem); }
        function onThemeApplied(name, problem, notes) { win.themeApplied(name, problem, notes); }
    }

    // Whether column `col` has a name of its own to change: not where the
    // sheet is a file's or calculated, whose columns are not ours.
    // True if its name was refused, with the bar lit to say why.
    function refusedRename(col) {
        var why = sheet.why || "";
        var column = sheet.columns[col];
        if (why.length === 0 || sheet.isConsts || !column)
            return false;
        if (!sheet.view && column.computed)
            return false;
        file.status = why;
        refusalRev++;
        return true;
    }

    function startEditing(seed) {
        // A calculated sheet has one formula, written in the box at the
        // top: Enter on any of its cells goes there, as for a column, and
        // an expression that gives no rows has no cell to ask about.
        if (sheet.view) {
            if (seed === null) {
                formulaField.forceActiveFocus();
                formulaField.selectAll();
            } else {
                refusedEdit();
            }
            return;
        }
        // The data of a view is its file's: no editor opens (D207).
        if (refusedEdit())
            return;
        if (!cellAt(curRow, curCol))
            return;
        if (sheet.isConsts && curCol !== 1)
            return;
        // A built-in constant is replaced by a constant of the same name,
        // not edited.
        if (sheet.isConsts && curRow >= sheet.nreal) {
            notice = "built in: add a constant of the same name to replace it";
            return;
        }
        // A formula column has one formula, written in the box at the top:
        // Enter on any cell of it goes there, and typing does nothing.
        var column = sheet.columns[curCol];
        if (!sheet.isConsts && column && column.computed) {
            if (seed === null) {
                formulaField.forceActiveFocus();
                formulaField.selectAll();
            }
            return;
        }
        anchorRow = curRow;
        anchorCol = curCol;
        byRow = false;
        byCol = false;
        editSeed = seed;
        editing = true;
        stopPicking();
    }

    // The colors of the references in a formula being edited, in the order
    // they are written, one each and then round again (gui-precedents).
    readonly property var refPalette: ["#e5484d", "#3e63dd", "#30a46c", "#f76b15", "#8e4ec6", "#12a594"]

    // The cells the formula being typed refers to, highlighted until the
    // reference is taken out of the text or the edit is done:
    // `[{top, left, bottom, right, start, end, color}]`, `start` and `end`
    // being where the reference is in the text.
    readonly property var refBoxes: (editing || formulaField.activeFocus) && !sheet.isConsts
        ? refsIn(formulaField.text, curRow, curCol, formulaIsColumn) : []
    // The box holds a column's formula, or a calculated sheet's, which is
    // written with no `=`, and is read for references all the same.
    readonly property bool formulaIsColumn: !editing && formulaField.activeFocus
        && (!!sheet.view || (!!sheet.columns[curCol] && !!sheet.columns[curCol].computed))

    // The blocks of this sheet that `[cols; rows]` references in `text`
    // name, as seen from the cell at `(row, col)`.
    function refsIn(text, row, col, bare) {
        var boxes = [];
        if (!bare && text.trim().charAt(0) !== "=")
            return boxes;
        var nRows = sheet.nrows, nCols = sheet.columns.length;
        // One end of a span: `*`, `*+n`, `*-n`, a position, `-n` from the
        // end, or for columns a name.
        var end = function(t, here, n, names) {
            t = t.trim();
            var m = /^\*\s*([+-])\s*(\d+)$/.exec(t);
            if (t === "*")
                return here;
            if (m)
                return here + (m[1] === "+" ? 1 : -1) * Number(m[2]);
            if (/^\d+$/.test(t))
                return Number(t);
            if (/^-\d+$/.test(t))
                return n + Number(t);
            if (names)
                for (var i = 0; i < names.length; i++)
                    if (names[i].name === t)
                        return i;
            return null;
        };
        // A whole slot, or `a..b`: `[from, to]`, or null.
        var span = function(t, here, n, names) {
            t = t.trim();
            if (t.length === 0)
                return [0, n - 1];
            if (t.indexOf("^") >= 0)
                return null;
            var ends = t.split("..");
            if (ends.length > 2)
                return null;
            var a = end(ends[0], here, n, names);
            var b = ends.length === 2 ? end(ends[1], here, n, names) : a;
            if (a === null || b === null)
                return null;
            return [Math.max(0, Math.min(a, b)), Math.min(n - 1, Math.max(a, b))];
        };
        // Quoted text is not a reference: blank it, keeping the places.
        var code = text.replace(/'(?:\\.|[^'\\])*'/g, function(q) { return " ".repeat(q.length); });
        var add = function(top, left, bottom, right, m, grab) {
            boxes.push({ top: top, left: left, bottom: bottom, right: right,
                start: m.index, end: m.index + m[0].length, grab: !!grab,
                absolute: !!grab && !/\*/.test(m[3]),
                color: refPalette[boxes.length % refPalette.length] });
        };
        var re = /([A-Za-z_][A-Za-z0-9_]*)?\[([^\[\];]*);([^\[\]]*)\]/g;
        var m;
        while ((m = re.exec(code)) !== null) {
            // Another sheet's cells are not on this one.
            if (m[1] && m[1] !== sheet.name)
                continue;
            var c = span(m[2], col, nCols, sheet.columns);
            var r = span(m[3], row, nRows, null);
            if (c && r && c[0] <= c[1] && r[0] <= r[1])
                add(r[0], c[0], r[1], c[1], m, true);
        }
        // This sheet's whole column, `Sales.Revenue`, and a column's name
        // alone, which is this row's cell in it.
        for (var i = 0; i < sheet.columns.length; i++) {
            var name = sheet.columns[i].name;
            if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name))
                continue;
            var whole = new RegExp("(?:^|[^A-Za-z0-9_.])" + sheet.name + "\\." + name + "(?![A-Za-z0-9_(\\[])", "g");
            while ((m = whole.exec(code)) !== null) {
                var lead = m[0].length - (sheet.name.length + 1 + name.length);
                add(0, i, nRows - 1, i, { index: m.index + lead, 0: m[0].slice(lead) });
            }
            // The same with a leading dot, `.Revenue`: this sheet's whole
            // column. A dot after a name, `)` or `]` is a method or a field.
            var dotted = new RegExp("(?:^|[^A-Za-z0-9_.)\\]])\\." + name + "(?![A-Za-z0-9_(\\[])", "g");
            while ((m = dotted.exec(code)) !== null) {
                var dot = m.index + m[0].length - (1 + name.length);
                add(0, i, nRows - 1, i, { index: dot, 0: m[0].slice(m[0].length - (1 + name.length)) });
            }
            var bare = new RegExp("(?:^|[^A-Za-z0-9_.\\[])" + name + "(?![A-Za-z0-9_.(\\[])", "g");
            while ((m = bare.exec(code)) !== null) {
                var at = m.index + m[0].length - name.length;
                add(row, i, row, i, { index: at, 0: name });
            }
        }
        // Another sheet's cells are not on this grid: its tab is marked in
        // the reference's color instead.
        for (var t = 0; t < tabs.length; t++) {
            var other = tabs[t].name;
            if (tabs[t].isConsts || other === sheet.name || !/^[A-Za-z_][A-Za-z0-9_]*$/.test(other))
                continue;
            var there = new RegExp("(?:^|[^A-Za-z0-9_.])(" + other + "(?:\\.[A-Za-z_][A-Za-z0-9_]*(?![A-Za-z0-9_(\\[])|\\[[^\\[\\];]*;[^\\[\\]]*\\]))", "g");
            while ((m = there.exec(code)) !== null) {
                var from = m.index + m[0].length - m[1].length;
                boxes.push({ sheet: other, top: -1, left: -1, bottom: -1, right: -1,
                    start: from, end: from + m[1].length, color: "" });
            }
        }
        boxes.sort(function(a, b) { return a.start - b.start; });
        for (var k = 0; k < boxes.length; k++)
            boxes[k].color = refPalette[k % refPalette.length];
        return boxes;
    }

    // The reference, written `[cols; rows]`, that the cell is in, if the
    // formula being edited has one: the one to grab and move.
    function refBoxAt(row, col) {
        var boxes = refBoxes;
        for (var i = 0; i < boxes.length; i++) {
            var b = boxes[i];
            if (b.grab && row >= b.top && row <= b.bottom && col >= b.left && col <= b.right)
                return b;
        }
        return null;
    }
    // A reference taken hold of by its cells, to be moved by the mouse:
    // `{box, row, col}`, the cell it was taken at; or null.
    property var refGrab: null
    function grabRef(row, col, box) {
        refGrab = { box: box, row: row, col: col };
        pickAbsolute = box.absolute;
        pickAt = box.start;
        pickLen = box.end - box.start;
        pickRow = row;
        pickCol = col;
        editor.forceActiveFocus();
    }
    // Move the grabbed reference so that it keeps its shape and the cell
    // it was taken at is now at `(row, col)`. The old cells are not kept: the
    // reference is rewritten where it stands, and so is the color.
    function moveRef(row, col) {
        var g = refGrab, b = g.box;
        var dr = row - g.row, dc = col - g.col;
        if (b.top + dr < 0 || b.bottom + dr > sheet.nrows - 1
                || b.left + dc < 0 || b.right + dc > sheet.columns.length - 1)
            return;
        editor.remove(pickAt, pickAt + pickLen);
        var ref = refForRange(b.top + dr, b.left + dc, b.bottom + dr, b.right + dc, pickAbsolute);
        editor.insert(pickAt, ref);
        pickLen = ref.length;
        editor.cursorPosition = pickAt + ref.length;
        pickRow = row;
        pickCol = col;
    }

    // The color of the first reference to the cell, or "".
    function refColorAt(row, col) {
        var boxes = refBoxes;
        for (var i = 0; i < boxes.length; i++) {
            var b = boxes[i];
            if (!b.sheet && row >= b.top && row <= b.bottom && col >= b.left && col <= b.right)
                return b.color;
        }
        return "";
    }
    // The color of the first reference to the sheet called `name`, or "".
    function refColorOfSheet(name) {
        var boxes = refBoxes;
        for (var i = 0; i < boxes.length; i++) {
            if (boxes[i].sheet === name)
                return boxes[i].color;
        }
        return "";
    }

    // The edge of a pane: a line, and a place to take hold of to change its
    // width. A grip half way down says that it can be dragged, since not
    // every desktop shows the pointer change plainly; both take the accent
    // under the pointer.
    // One drawing of a plot, on a page of its own to fade in over the last.
    component PlotShot: Rectangle {
        property int drawW
        property int drawH
        property string plot
        property alias source: shotImage.source
        readonly property alias status: shotImage.status
        readonly property alias imageWidth: shotImage.width
        readonly property alias imageHeight: shotImage.height
        readonly property alias paintedWidth: shotImage.paintedWidth
        readonly property alias paintedHeight: shotImage.paintedHeight
        anchors.fill: parent
        color: win.pageColor
        opacity: 0
        Image {
            id: shotImage
            x: 12
            // The size it was drawn at, or less where the pane has no room for
            // that: scaled whole, never cut off.
            width: Math.max(0, Math.min(parent.drawW, parent.width - 24))
            height: Math.max(0, Math.min(parent.drawH, parent.height - 8))
            fillMode: Image.PreserveAspectFit
            horizontalAlignment: Image.AlignHCenter
            verticalAlignment: Image.AlignTop
            sourceSize.width: parent.drawW * Screen.devicePixelRatio
            sourceSize.height: parent.drawH * Screen.devicePixelRatio
        }
    }

    // A note: its words as rendered Markdown, or as source to edit, as a
    // Markdown cell of a notebook is. The pencil in its head, or a double
    // click on the words, edits; the eye, Ctrl-Enter, or leaving the text
    // keeps what was typed.
    function inNotes(item) {
        while (item && item !== notesPane)
            item = item.parent;
        return item === notesPane;
    }
    function stepNotes() {
        if (showNotes && inNotes(activeFocusItem)) {
            showNotes = false;
            grid.forceActiveFocus();
            return;
        }
        showNotes = true;
        drawNotes();
        Qt.callLater(focusFirstCard);
    }
    // A click in the pane brings the keyboard with it, so that Tab goes round
    // the pane from there.
    function holdNotes() {
        if (showNotes && !inNotes(activeFocusItem))
            notesPane.forceActiveFocus();
    }
    // Every place Tab stops in the notes pane, in the order it is laid out.
    function noteStops() {
        var out = [];
        (function walk(item) {
            if (!item.visible || !item.enabled) return;
            if (item.activeFocusOnTab) out.push(item);
            for (var i = 0; i < item.children.length; i++)
                walk(item.children[i]);
        })(notesPane);
        return out;
    }
    function focusFirstCard() {
        var stops = noteStops();
        var first = stops.find(function(s) { return s.objectName === "noteToggle"; }) || stops[0];
        if (first) first.forceActiveFocus(Qt.TabFocusReason);
    }
    // Tab goes round the pane; in a pinned note, which is not in it, round as usual.
    function noteTab(from, way) {
        var stops = noteStops(), at = stops.indexOf(from);
        var next = at < 0 ? from.nextItemInFocusChain(way > 0) : stops[(at + way + stops.length) % stops.length];
        if (next) next.forceActiveFocus(way > 0 ? Qt.TabFocusReason : Qt.BacktabFocusReason);
    }
    // Words to read that can be selected with the mouse and copied.
    component CopyText: TextEdit {
        readOnly: true
        selectByMouse: true
        textFormat: TextEdit.MarkdownText
        wrapMode: TextEdit.Wrap
        color: win.textColor
        selectionColor: win.accentColor
        selectedTextColor: win.pageColor
        font.family: win.font.family
        font.pixelSize: win.fontSize
        HoverHandler { cursorShape: parent.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.IBeamCursor }
    }
    component NoteCard: Rectangle {
        id: card
        property string target: ""
        property string noteText: ""
        // "note" or "prompt".
        property string kind: "note"
        property bool source: false
        // A cross in the head, for a note that stands over the sheet.
        property bool closable: false
        signal keep(string target, string text)
        signal closed()
        // The note cut into its Markdown, headings and code.
        readonly property var blocks: win.noteBlocksOf(win.cardKey(card), noteText)
        // What of it is shown: nothing under a folded heading, up to the next
        // heading as high.
        readonly property var shownBlocks: {
            var out = [], under = 0;
            for (var i = 0; i < blocks.length; i++) {
                var b = blocks[i];
                if (b.h && (under === 0 || b.h <= under)) {
                    var shut = win.foldedNotes[b.key] === true;
                    under = shut ? b.h : 0;
                    out.push({h: b.h, t: b.t, key: b.key, shut: shut});
                } else if (under === 0) {
                    out.push(b.c === undefined ? b
                        : {c: b.c, key: b.key, shut: win.foldedNotes[b.key] === true});
                }
            }
            return out;
        }
        // Code in a palette of its own, one for a dark page and one for a
        // light, so that its parts are told apart in any theme.
        readonly property string codeStyle: {
            var dark = win.pageColor.hslLightness < 0.5;
            var ink = dark
                ? {k: "#c678dd", s: "#98c379", n: "#d19a66", f: "#61afef", t: "#e5c07b", v: "#e06c75", p: "#e06c75", a: "#e5c07b", o: "#56b6c2", c: "#7f848e"}
                : {k: "#a626a4", s: "#3f8f3e", n: "#b35c00", f: "#2f66d0", t: "#9a6a00", v: "#c4372c", p: "#c4372c", a: "#9a6a00", o: "#0b7c99", c: "#8a8b90"};
            var css = "";
            for (var key in ink)
                css += "." + key + "{color:" + ink[key]
                    + (key === "k" ? ";font-weight:bold" : key === "c" ? ";font-style:italic" : "") + "} ";
            return "<style>" + css + "</style>";
        }
        function edit() {
            card.source = true;
            editor.forceActiveFocus();
        }
        function fold(key) {
            var folded = Object.assign({}, win.foldedNotes);
            folded[key] = !folded[key];
            win.foldedNotes = folded;
        }
        color: win.pageColor
        border.color: win.lineColor
        radius: 4
        implicitHeight: cardColumn.implicitHeight + 14
        Component.onCompleted: source = false
        function finish() {
            if (editor.text !== noteText)
                card.keep(target, editor.text);
        }
        // Keep the text and leave the keyboard on the pencil, so that Tab
        // goes on round the notes and not to the grid.
        function commit() {
            card.finish();
            card.source = false;
            toggleButton.forceActiveFocus(Qt.TabFocusReason);
            // Again once the edit has drawn, should that have moved it.
            Qt.callLater(function() { toggleButton.forceActiveFocus(Qt.TabFocusReason); });
        }
        function toggle() {
            if (card.source) {
                card.commit();
            } else {
                card.source = true;
                editor.forceActiveFocus();
            }
        }
        onNoteTextChanged: if (!editor.activeFocus) editor.text = noteText
        ColumnLayout {
            id: cardColumn
            x: 8
            y: 7
            width: parent.width - 16
            spacing: 4
            RowLayout {
                Layout.fillWidth: true
                spacing: 2
                Text {
                    Layout.fillWidth: true
                    text: card.kind === "prompt" ? "Prompt" : "Note"
                    color: win.mutedColor
                    font.family: win.font.family
                    font.pixelSize: win.captionSize
                }
                // As GitHub does: a pencil to write, an eye to see it rendered.
                Item {
                    id: toggleButton
                    objectName: "noteToggle"
                    activeFocusOnTab: true
                    Layout.preferredWidth: win.fontSize * 1.6
                    Layout.preferredHeight: win.fontSize * 1.6
                    Keys.onPressed: function(event) {
                        if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                            card.toggle();
                            event.accepted = true;
                        }
                    }
                    Keys.onTabPressed: win.noteTab(toggleButton, 1)
                    Keys.onBacktabPressed: win.noteTab(toggleButton, -1)
                    Rectangle {
                        anchors.fill: parent
                        radius: 4
                        color: "transparent"
                        border.width: 2
                        border.color: win.accentColor
                        visible: toggleButton.activeFocus
                    }
                    NoteIcon {
                        anchors.centerIn: parent
                        width: win.fontSize * 1.1
                        height: win.fontSize * 1.1
                        kind: card.source ? "eye" : "pencil"
                        ink: toggleArea.containsMouse ? win.accentColor : win.mutedColor
                    }
                    MouseArea {
                        id: toggleArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: card.toggle()
                        onContainsMouseChanged: win.hover(this, containsMouse ? (card.source ? "Preview the " : "Edit the ") + card.kind + (card.source ? "" : " as Markdown") : "", false)
                        Component.onDestruction: win.hover(this, "", false)
                    }
                }
                Item {
                    visible: card.closable
                    Layout.preferredWidth: win.fontSize * 1.6
                    Layout.preferredHeight: win.fontSize * 1.6
                    NoteIcon {
                        anchors.centerIn: parent
                        width: win.fontSize * 0.9
                        height: win.fontSize * 0.9
                        kind: "close"
                        ink: closeArea.containsMouse ? win.accentColor : win.mutedColor
                    }
                    MouseArea {
                        id: closeArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: { card.finish(); card.closed(); }
                    }
                }
            }
            // Source and preview stand in the same place and the card is as high as
            // the taller of them, so that the words do not jump as it is toggled.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.max(editor.implicitHeight, preview.implicitHeight)
            TextArea {
                id: editor
                visible: card.source
                width: parent.width
                text: card.noteText
                wrapMode: TextEdit.Wrap
                selectByMouse: true
                color: win.textColor
                font.family: win.font.family
                font.pixelSize: win.fontSize
                placeholderText: "Markdown"
                background: null
                padding: 0
                topPadding: 0
                bottomPadding: 0
                leftPadding: 0
                rightPadding: 0
                onActiveFocusChanged: if (!activeFocus) card.finish()
                Keys.onPressed: function(event) {
                    var ctrl = event.modifiers & (Qt.ControlModifier | Qt.MetaModifier);
                    if (ctrl && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
                        card.commit();
                        event.accepted = true;
                    } else if (event.key === Qt.Key_Escape) {
                        card.commit();
                        event.accepted = true;
                    }
                }
            }
            Column {
                id: preview
                visible: !card.source
                width: parent.width
                spacing: 6
                Text {
                    visible: card.noteText.length === 0
                    width: parent.width
                    text: "Double-click to write a " + card.kind
                    wrapMode: Text.Wrap
                    color: win.mutedColor
                    font.family: win.font.family
                    font.pixelSize: win.fontSize
                    TapHandler { acceptedButtons: Qt.LeftButton; onDoubleTapped: card.edit() }
                }
                Repeater {
                    model: card.shownBlocks
                    Item {
                        id: piece
                        required property var modelData
                        readonly property bool heading: modelData.h !== undefined
                        readonly property bool code: modelData.c !== undefined
                        width: preview.width
                        implicitHeight: code ? codeBox.height : words.implicitHeight
                        // The caret of a heading or code: down while it is open.
                        Item {
                            visible: piece.heading || piece.code
                            width: win.fontSize * 1.2
                            height: piece.code ? win.fontSize * 1.6 + 4 : words.implicitHeight
                            Chevron {
                                anchors.centerIn: parent
                                dir: piece.modelData.shut ? 90 : 180
                                tint: caretArea.containsMouse ? win.accentColor : win.mutedColor
                            }
                            MouseArea {
                                id: caretArea
                                anchors.fill: parent
                                hoverEnabled: true
                                cursorShape: Qt.PointingHandCursor
                                onClicked: card.fold(piece.modelData.key)
                            }
                        }
                        CopyText {
                            id: words
                            visible: !piece.code
                            x: piece.heading ? win.fontSize * 1.4 : 0
                            width: parent.width - x
                            text: piece.code ? "" : piece.modelData.t
                            onLinkActivated: function(link) { win.openLink(link); }
                            TapHandler { acceptedButtons: Qt.LeftButton; onDoubleTapped: card.edit() }
                        }
                        Rectangle {
                            id: codeBox
                            visible: piece.code
                            x: win.fontSize * 1.4
                            width: parent.width - x
                            height: codeText.implicitHeight + 14
                            color: win.panelColor
                            radius: 4
                            Flickable {
                                x: 8
                                y: 6
                                width: parent.width - 16
                                height: parent.height - 6
                                contentWidth: codeText.implicitWidth
                                contentHeight: codeText.implicitHeight
                                flickableDirection: Flickable.HorizontalFlick
                                boundsBehavior: Flickable.StopAtBounds
                                clip: true
                                ScrollBar.horizontal: ScrollBar {}
                                CopyText {
                                    id: codeText
                                    text: piece.code ? card.codeStyle + "<div style=\"white-space: pre\">"
                                        + (piece.modelData.shut ? piece.modelData.c.split("\n")[0] + " <span class=\"c\">\u2026</span>" : piece.modelData.c)
                                        + "</div>" : ""
                                    textFormat: TextEdit.RichText
                                    wrapMode: TextEdit.NoWrap
                                    TapHandler { acceptedButtons: Qt.LeftButton; onDoubleTapped: card.edit() }
                                }
                            }
                        }
                    }
                }
            }
            }
            CopyText {
                visible: card.kind === "prompt"
                Layout.fillWidth: true
                textFormat: TextEdit.RichText
                text: "Tell your LLM <i><font color=\"" + win.accentColor + "\">omasheet run "
                    + file.fileName.replace(/&/g, "&amp;").replace(/</g, "&lt;") + "</font></i> to apply all"
                color: win.mutedColor
                font.pixelSize: win.captionSize
            }
        }
    }

    // A dot in the top left corner of what has a note, and the note, rendered,
    // in a tip while the pointer is on it. Both go with the notes icon.
    component NoteTip: Item {
        id: noted
        property string text: ""
        anchors.fill: parent
        visible: text.length > 0 && win.showNotes
        Rectangle {
            anchors.top: parent.top
            anchors.left: parent.left
            anchors.margins: 1
            width: 6
            height: 6
            radius: 3
            color: win.accentColor
        }
        HoverHandler { id: noteHover }
        ToolTip {
            visible: noteHover.hovered && noted.visible && !win.editing
            delay: 400
            width: win.fontSize * 24
            padding: 8
            contentItem: Column {
                spacing: 3
                Text {
                    text: "Note"
                    color: win.mutedColor
                    font.family: win.font.family
                    font.pixelSize: win.captionSize
                }
                Text {
                    width: parent.width
                    text: noted.text
                    textFormat: Text.MarkdownText
                    wrapMode: Text.Wrap
                    color: win.textColor
                    font.family: win.font.family
                    font.pixelSize: win.fontSize
                }
            }
            background: Rectangle {
                color: win.pageColor
                border.color: win.lineColor
                radius: 4
            }
        }
    }

    // The pictures of the notes: a page, a pencil, an eye and a cross, in one ink.
    component NoteIcon: Canvas {
        property string kind: "note"
        property color ink: win.mutedColor
        onKindChanged: requestPaint()
        onInkChanged: requestPaint()
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        onPaint: {
            var c = getContext("2d");
            c.reset();
            if (width < 4 || height < 4)
                return;
            var w = width, h = height, m = Math.min(w, h);
            c.strokeStyle = ink;
            c.lineWidth = Math.max(1.3, m * 0.1);
            c.lineJoin = "round";
            c.lineCap = "round";
            c.beginPath();
            if (kind === "eye") {
                c.moveTo(w * 0.04, h * 0.5);
                c.quadraticCurveTo(w * 0.5, h * -0.15, w * 0.96, h * 0.5);
                c.quadraticCurveTo(w * 0.5, h * 1.15, w * 0.04, h * 0.5);
                c.stroke();
                c.beginPath();
                c.arc(w * 0.5, h * 0.5, m * 0.17, 0, 2 * Math.PI);
            } else if (kind === "pencil") {
                c.moveTo(w * 0.14, h * 0.86);
                c.lineTo(w * 0.2, h * 0.62);
                c.lineTo(w * 0.66, h * 0.16);
                c.lineTo(w * 0.84, h * 0.34);
                c.lineTo(w * 0.38, h * 0.8);
                c.closePath();
                c.moveTo(w * 0.56, h * 0.26);
                c.lineTo(w * 0.74, h * 0.44);
            } else if (kind === "close") {
                c.moveTo(w * 0.2, h * 0.2);
                c.lineTo(w * 0.8, h * 0.8);
                c.moveTo(w * 0.8, h * 0.2);
                c.lineTo(w * 0.2, h * 0.8);
            } else if (kind === "report") {
                // A page with a corner folded, a heading and a bar chart:
                // words and figures together.
                c.moveTo(w * 0.62, h * 0.06);
                c.lineTo(w * 0.16, h * 0.06);
                c.lineTo(w * 0.16, h * 0.94);
                c.lineTo(w * 0.84, h * 0.94);
                c.lineTo(w * 0.84, h * 0.28);
                c.closePath();
                c.lineTo(w * 0.62, h * 0.28);
                c.lineTo(w * 0.84, h * 0.28);
                c.moveTo(w * 0.3, h * 0.28);
                c.lineTo(w * 0.48, h * 0.28);
                c.moveTo(w * 0.33, h * 0.8);
                c.lineTo(w * 0.33, h * 0.68);
                c.moveTo(w * 0.5, h * 0.8);
                c.lineTo(w * 0.5, h * 0.57);
                c.moveTo(w * 0.67, h * 0.8);
                c.lineTo(w * 0.67, h * 0.46);
            } else {
                c.rect(w * 0.2, h * 0.08, w * 0.6, h * 0.84);
                c.moveTo(w * 0.34, h * 0.32);
                c.lineTo(w * 0.66, h * 0.32);
                c.moveTo(w * 0.34, h * 0.5);
                c.lineTo(w * 0.66, h * 0.5);
                c.moveTo(w * 0.34, h * 0.68);
                c.lineTo(w * 0.52, h * 0.68);
            }
            c.stroke();
        }
    }

    component PaneEdge: MouseArea {
        id: paneEdge
        readonly property bool lit: containsMouse || pressed
        // Where the line is, from the left of this.
        property int lineAt: 3
        // Along the top, between one pane and the one under it, in place of
        // down the left side.
        property bool flat: false
        x: flat ? 0 : -lineAt
        y: flat ? -lineAt : 0
        z: 2
        width: flat ? parent.width : 9
        height: flat ? 9 : parent.height
        hoverEnabled: true
        cursorShape: flat ? Qt.SplitVCursor : Qt.SplitHCursor
        Rectangle {
            x: paneEdge.flat ? 0 : paneEdge.lineAt
            y: paneEdge.flat ? paneEdge.lineAt : 0
            width: paneEdge.flat ? paneEdge.width : paneEdge.lit ? 2 : 1
            height: !paneEdge.flat ? paneEdge.height : paneEdge.lit ? 2 : 1
            color: paneEdge.lit ? win.accentColor : win.lineColor
        }
        Rectangle {
            x: paneEdge.flat ? (paneEdge.width - width) / 2 : Math.max(0, paneEdge.lineAt - 2)
            y: paneEdge.flat ? Math.max(0, paneEdge.lineAt - 2) : (paneEdge.height - height) / 2
            width: paneEdge.flat ? Math.min(44, paneEdge.width) : 6
            height: paneEdge.flat ? 6 : Math.min(44, paneEdge.height)
            radius: 3
            color: paneEdge.lit ? win.accentColor : Qt.tint(win.pageColor,
                Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.5))
        }
    }

    // Marks under the references in a formula's text, each in the color
    // its cells have on the grid. Put in a text control as a child.
    // A chevron drawn as the sort caret is, so the two match: `dir` is
    // where it points, 0 up, 90 right, 180 down.
    component Chevron: Item {
        id: chev
        property real dir: 0
        property color tint: win.accentColor
        readonly property real span: Math.round(win.noteSize * 0.95)
        readonly property real arm: span / 2 / Math.cos(40 * Math.PI / 180)
        readonly property real thick: Math.max(2, Math.round(win.noteSize / 6))
        width: span
        height: span
        rotation: dir
        Item {
            id: shape
            width: chev.span
            height: Math.ceil(chev.arm * Math.sin(40 * Math.PI / 180) + chev.thick)
            anchors.centerIn: parent
            Rectangle {
                x: chev.span / 2 - chev.arm
                width: chev.arm
                height: chev.thick
                radius: chev.thick / 2
                color: chev.tint
                transformOrigin: Item.Right
                rotation: -40
            }
            Rectangle {
                x: chev.span / 2
                width: chev.arm
                height: chev.thick
                radius: chev.thick / 2
                color: chev.tint
                transformOrigin: Item.Left
                rotation: 40
            }
        }
    }
    component RefMarks: Item {
        id: marks
        required property var edit
        anchors.fill: parent
        Repeater {
            model: win.refBoxes
            Item {
                required property var modelData
                // The boxes are read from the formula box's text, which can be a
                // keystroke ahead of this editor's: a place past its end is not
                // drawn, and not asked of the text control.
                readonly property bool inText: modelData.end <= marks.edit.length
                readonly property rect a: inText ? marks.edit.positionToRectangle(modelData.start) : Qt.rect(0, 0, 0, 0)
                readonly property rect b: inText ? marks.edit.positionToRectangle(modelData.end) : Qt.rect(0, 0, 0, 0)
                visible: inText && a.y === b.y && b.x > a.x
                x: a.x
                y: a.y
                width: b.x - a.x
                height: a.height
                Rectangle {
                    anchors.fill: parent
                    color: modelData.color
                    opacity: 0.22
                }
                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 2
                    color: modelData.color
                }
            }
        }
    }

    // The box at the top shows what is typed in a cell as it is typed, and
    // the cell's source again once the edit is done.
    // The box shows what the cursor is on, and its text is a binding so
    // that it follows the cursor, the sheet and the cell as they change.
    // Typing in the box, or in a cell that echoes into it, breaks the
    // binding; this puts it back. A written-once text would be left behind
    // by a tab or a cell pressed with the mouse, which takes no focus from
    // the box and so leaves every `activeFocus` guard to skip.
    function resetBox() {
        if (formulaField.activeFocus)
            return;
        formulaField.text = Qt.binding(function() { return formulaField.shown; });
    }

    function stopEditing() {
        editing = false;
        formulaOpen = false;
        stopPicking();
        resetBox();
        grid.forceActiveFocus();
    }

    // A click away from the cell being edited writes what is typed, as
    // Enter does, and goes where the click went: it is not an Escape.
    function commitEditing() {
        if (editing && editor)
            editor.finish(0, 0);
        else
            stopEditing();
    }

    // F2 on a whole column: its header cell takes the new name.
    signal renameColumnAsked(int col)
    // The tab whose sheet is being renamed in place, or -1.
    property int renamingTab: -1

    // The text field a formula is being typed into, if any: the cell's own
    // editor or the entry box.
    property var editor: null

    // Whether a click on a cell should add a reference to the formula
    // being typed, rather than move the selection.
    function canPick() {
        return !!editor && !sheet.isConsts && editor.text.trim().charAt(0) === "=";
    }

    // Whether an arrow key should pick a cell rather than move in the text:
    // while a pick is under way, or where a reference may go: after `=`, a
    // bracket, a separator or an operator, before the end, a closing bracket,
    // a separator or an operator, and not inside a reference's `[ ]`.
    // Anywhere else, such as on or among the references already written,
    // the arrows move in the text as usual.
    function arrowPicks() {
        if (!canPick())
            return false;
        if (pickRow >= 0)
            return true;
        // Quoted text is no part of the formula's shape.
        var text = editor.text.replace(/'(\\.|[^'\\])*'?|"(\\.|[^"\\])*"?/g, function(q) { return q.replace(/./g, "x"); });
        var before = text.slice(0, editor.cursorPosition);
        var after = text.slice(editor.cursorPosition).replace(/^\s+/, "");
        if ((before.match(/\[/g) || []).length > (before.match(/\]/g) || []).length)
            return false;
        // Nor in the middle of an operator such as `//` or `<=`.
        if (/[=<>!\/*.^]$/.test(before) && /^[=<>!\/*.^]/.test(text.slice(editor.cursorPosition)))
            return false;
        return /([=(,;+\-*\/<>!^]|\.\.|\b(and|or|not|in))\s*$/.test(before)
            && /^($|[),;\]+\-*\/<>=!^]|\.\.|(and|or|in)\b)/.test(after);
    }

    // The reference a cell is written by, from the formula being typed:
    // relative to the edited cell, or by row number when `absolute`.
    function refFor(row, col, absolute) {
        var name = sheet.columns[col].name;
        var offset = row - curRow;
        var step = function(n) { return n === 0 ? "*" : "*" + (n > 0 ? "+" : "-") + Math.abs(n); };
        if (absolute) {
            return "[" + name + "; " + row + "]";
        } else if (sheet.columns[curCol] && sheet.columns[curCol].computed) {
            // A column formula names columns: it is the same for every row.
            return offset === 0 ? name : "[" + name + "; " + step(offset) + "]";
        } else {
            // A formula in one cell counts rows and columns from itself.
            return "[" + step(col - curCol) + "; " + step(offset) + "]";
        }
    }

    // The reference to the cells from `(r0, c0)` to `(r1, c1)`, written as
    // `refFor` writes one cell, with `..` between the ends that differ.
    function refForRange(r0, c0, r1, c1, absolute) {
        if (r0 === r1 && c0 === c1)
            return refFor(r0, c0, absolute);
        var top = Math.min(r0, r1), bottom = Math.max(r0, r1);
        var left = Math.min(c0, c1), right = Math.max(c0, c1);
        var span = function(a, b, one) { return a === b ? one(a) : one(a) + ".." + one(b); };
        var step = function(n) { return n === 0 ? "*" : "*" + (n > 0 ? "+" : "-") + Math.abs(n); };
        var rows = absolute ? span(top, bottom, function(r) { return "" + r; })
                            : span(top - curRow, bottom - curRow, step);
        var cols = left === right ? sheet.columns[left].name
            : absolute ? span(left, right, function(c) { return "" + c; })
            : span(left - curCol, right - curCol, step);
        // A formula in one cell counts its columns from itself too.
        if (left === right && !absolute && !(sheet.columns[curCol] && sheet.columns[curCol].computed))
            cols = step(left - curCol);
        return "[" + cols + "; " + rows + "]";
    }

    // A press on a cell while a formula is typed: its reference goes in at
    // the cursor, and a drag from here makes it a range. With `more`, or
    // straight after another reference, it is one more in a list, after a
    // comma.
    property bool pickAbsolute: false
    function pickPress(row, col, absolute, more) {
        if (!canPick() || !sheet.columns[col])
            return;
        // The caret inside a reference written already: the cell clicked
        // takes its place, and the old one is gone.
        if (!more && editor.selectionStart === editor.selectionEnd) {
            var pos = editor.selectionStart, boxes = refBoxes;
            for (var i = 0; i < boxes.length; i++) {
                if (boxes[i].grab && pos > boxes[i].start && pos < boxes[i].end) {
                    editor.remove(boxes[i].start, boxes[i].end);
                    editor.cursorPosition = boxes[i].start;
                    break;
                }
            }
        }
        var at = editor.selectionStart;
        editor.remove(at, editor.selectionEnd);
        // Straight after another reference, it is one more in a list too.
        var before = editor.text.slice(0, at);
        if ((more && !/(^\s*=|[(,;])\s*$/.test(before)) || /\]\s*$/.test(before)) {
            editor.insert(at, ", ");
            at += 2;
        }
        pickAbsolute = absolute;
        pickAt = at;
        pickLen = 0;
        pickFromRow = row;
        pickFromCol = col;
        pickDrag(row, col);
        editor.forceActiveFocus();
    }

    // Drag a pick begun by `pickPress` to `(row, col)`.
    function pickDrag(row, col) {
        if (pickAt < 0 || !editor)
            return;
        if (refGrab) {
            moveRef(Math.max(0, Math.min(sheet.nrows - 1, row)),
                    Math.max(0, Math.min(sheet.columns.length - 1, col)));
            return;
        }
        row = Math.max(0, Math.min(sheet.nrows - 1, row));
        col = Math.max(0, Math.min(sheet.columns.length - 1, col));
        editor.remove(pickAt, pickAt + pickLen);
        var ref = refForRange(pickFromRow, pickFromCol, row, col, pickAbsolute);
        editor.insert(pickAt, ref);
        pickLen = ref.length;
        editor.cursorPosition = pickAt + ref.length;
        pickRow = row;
        pickCol = col;
    }

    // Move the keyboard's formula-reference pick by `dRow`/`dCol` cells,
    // writing (or rewriting, if one is already under way) the reference it
    // lands on, exactly as a click on that cell would. Returns whether
    // there was a formula to pick a cell for.
    function pickArrow(dRow, dCol, absolute, extend, toEnd) {
        if (!canPick() || sheet.nrows === 0 || sheet.columns.length === 0)
            return false;
        if (pickRow < 0) {
            pickRow = curRow;
            pickCol = curCol;
            pickAt = editor.selectionStart;
            editor.remove(pickAt, editor.selectionEnd);
            pickLen = 0;
        } else {
            editor.remove(pickAt, pickAt + pickLen);
        }
        var clampRow = function(r) { return Math.max(0, Math.min(sheet.nrows - 1, r)); };
        var clampCol = function(c) { return Math.max(0, Math.min(sheet.columns.length - 1, c)); };
        // Shift grows a range from where it started: the next cell, if no
        // pick was under way. Without it the pick is one cell again.
        if (extend && pickFromRow < 0) {
            pickFromRow = clampRow(pickRow + dRow);
            pickFromCol = clampCol(pickCol + dCol);
        }
        // Ctrl goes all the way to the first or last cell.
        var far = toEnd ? Math.max(sheet.nrows, sheet.columns.length) : 1;
        pickRow = clampRow(pickRow + dRow * far);
        pickCol = clampCol(pickCol + dCol * far);
        if (!extend) {
            pickFromRow = pickRow;
            pickFromCol = pickCol;
        }
        var ref = refForRange(pickFromRow, pickFromCol, pickRow, pickCol, absolute);
        editor.insert(pickAt, ref);
        pickLen = ref.length;
        editor.cursorPosition = pickAt + ref.length;
        revealAt(pickRow, pickCol);
        return true;
    }

    // Take back the reference of a keyboard pick under way, and go on
    // typing. Returns whether there was one.
    function cancelPick() {
        if (pickRow < 0)
            return false;
        editor.remove(pickAt, pickAt + pickLen);
        editor.cursorPosition = pickAt;
        stopPicking();
        return true;
    }

    // End a keyboard pick under way, so that the next arrow pressed starts
    // a fresh one from the edited cell rather than carrying on from here.
    function stopPicking() {
        refGrab = null;
        pickRow = -1;
        pickCol = -1;
        pickFromRow = -1;
        pickFromCol = -1;
        pickAt = -1;
        pickLen = 0;
    }

    // Go to the box at the top, to write what the cell holds there. A
    // cell of a formula column renames the column, as the whole column does.
    function editInBox() {
        if (tabs.length === 0)
            return;
        stopEditing();
        // A whole column renames it in its header, and the whole sheet in
        // its tab.
        if (selKind === "column" || selKind === "all") {
            if (sheet.isConsts)
                return;
            notice = "";
            if (selKind === "all")
                renamingTab = tab;
            else if (selLeft === selRight && sheet.columns[selLeft])
                renameColumnAsked(selLeft);
            return;
        }
        // A calculated sheet has one formula wherever the cursor is, and an
        // expression that gives no rows leaves no cell to stand on: F2
        // still reaches the formula, which is the only way to put it right.
        if (sheet.view) {
            notice = "";
            formulaField.forceActiveFocus();
            formulaField.selectAll();
            return;
        }
        // A block of cells has no one cell to edit.
        if (!hasCursor || selTop !== selBottom || selLeft !== selRight || !cellAt(curRow, curCol))
            return;
        if (!sheet.isConsts && sheet.columns[curCol] && sheet.columns[curCol].computed) {
            notice = "";
            renameColumnAsked(curCol);
            return;
        }
        formulaField.forceActiveFocus();
        formulaField.selectAll();
    }

    // What the box at the top is editing while it has the keyboard: the
    // cell, and the source it held then. Null once written or given up.
    property var barEdit: null

    function writeCell(row, col, text) {
        keeping(row + 1, 0, function() {
            if (sheet.isConsts) {
                if (col === 1)
                    file.setConst(row, text);
            } else {
                file.setCell(tab, row, col, text);
            }
        });
    }

    // A click out of the box at the top writes what is typed there, as Enter
    // does. Nothing is written where the text is as it was, or the cursor or
    // the cell's source has changed under it.
    function commitBar() {
        var was = barEdit;
        barEdit = null;
        if (!was || formulaField.readOnly || formulaField.text === was.source
                || was.tab !== tab || was.row !== curRow || was.col !== curCol
                || formulaField.source !== was.source)
            return;
        stopPicking();
        writeCell(was.row, was.col, formulaField.text);
    }

    function commit(text, dRow, dCol) {
        var row = curRow, col = curCol;
        barEdit = null;
        editing = false;
        formulaOpen = false;
        stopPicking();
        writeCell(row, col, text);
        selectCell(row + dRow, col + dCol, false);
        grid.forceActiveFocus();
        resetBox();
    }

    // Whole rows or columns cut with Ctrl+X, waiting to be put down with
    // Ctrl+V: `{tab, rows, first, count}`; a whole sheet, `{tab, sheet}`;
    // or null.
    property var grabbed: null
    // The whole rows or columns last cut, shared by every window on the
    // file (see App.qml): a window that did not cut them can still move them.
    property QtObject cutHold: QtObject { property var grab: null; property var copy: null }
    readonly property var foreign: grabbed !== null ? grabbed : cutHold.grab
    // Why the last move was refused, shown in the footer.
    property string notice: ""
    // What the pointer is resting on, or a fault in what is being typed,
    // said in the footer for as long as it holds: where a tip would have
    // been. It is set by `hover` from whatever has something to say, and
    // cleared by the same one, the last to speak being the one heard.
    property string hint: ""
    property bool hintBad: false
    // What the selected cell's calculation warns of: its value is there, but
    // not quite what was asked for (an uncertain value beside a Complex).
    readonly property string cellWarning: {
        var c = cellAt(curRow, curCol);
        return c && c.w ? c.w : "";
    }
    // The selected cell's value in full where the grid shows it cut or
    // rounded, so that moving onto it with the arrow keys says what pointing
    // at it does.
    // A cell that failed to calculate says why instead.
    readonly property string cellFull: {
        var c = cellAt(curRow, curCol);
        return c ? (c.e || c.x || "") : "";
    }
    readonly property bool cellFailed: {
        var c = cellAt(curRow, curCol);
        return !!c && !!c.e;
    }
    // What the column of the cursor accepts, in the locale's way of writing
    // it, said in the footer when nothing else is: nothing for a formula
    // column, whose cells are not typed in. Once a cell holds a number, its
    // type instead.
    readonly property string entryHint: {
        // A cell that has a number says what type it is, a literal or a
        // result; what to type is for the cell with nothing in it.
        var held = hasCursor ? cellAt(curRow, curCol) : null;
        if (held && held.t && !held.e && !sheet.isConsts)
            return held.t;
        var column = hasCursor ? sheet.columns[curCol]
            : selKind === "column" && selLeft === selRight ? sheet.columns[selLeft] : undefined;
        return column && column.type && !column.computed && !sheet.isConsts ? file.entryHint(column.type) : "";
    }
    property var hintFrom: null
    function hover(from, text, bad) {
        if (text.length > 0) {
            hintFrom = from;
            hint = text;
            hintBad = !!bad;
        } else if (hintFrom === from) {
            hintFrom = null;
            hint = "";
            hintBad = false;
        }
    }
    // Whether the selection was last made from a row number or a column
    // header, to tell a row from a column where one selection is both.
    property bool byRow: false
    property bool byCol: false
    readonly property bool wholeColumns: !sheet.isConsts && sheet.columns.length > 0
        && selTop === 0 && selBottom >= sheet.nrows - 1
    readonly property bool wholeRows: !sheet.isConsts && sheet.nrows > 0
        && selLeft === 0 && selRight >= sheet.columns.length - 1
    // What is selected: whole "row"s, whole "column"s, "all" of the sheet,
    // or a block of "cells". The menu and the keys act on rows only for rows
    // and cells, and on columns only for columns and cells.
    readonly property string selKind: {
        if (sheet.isConsts || sheet.nrows === 0)
            return "cells";
        // One cell of a sheet with one row is a cell, unless its header or
        // row number was what was clicked.
        // Every cell of the sheet, picked by Select All or a drag, is the
        // sheet.
        if (wholeColumns && wholeRows && !byRow && !byCol)
            return sheet.nrows > 1 || sheet.columns.length > 1 ? "all" : "cells";
        // A block of cells that happens to run the length of its columns is
        // still a block: whole columns are those picked by their headers,
        // so a cut of one and a cut of the other are not mistaken.
        var cols = wholeColumns && byCol;
        var rows = wholeRows && (byRow || sheet.columns.length > 1);
        if (cols && rows)
            return byRow ? "row" : "column";
        return rows ? "row" : cols ? "column" : "cells";
    }
    // Whole rows or columns are selected as a whole, with no cell of their
    // own to show at the top or to outline.
    readonly property bool hasCursor: selKind === "cells"
    // One whole column selected that is calculated: it has one formula, as
    // a cell of it has, and the box keeps showing it.
    readonly property bool oneFormula: selKind === "column" && selLeft === selRight
        && selLeft < sheet.columns.length && sheet.columns[selLeft].computed
    // Several cells that are not whole rows, columns or the sheet.
    readonly property bool isBlock: selKind === "cells" && !sheet.isConsts
        && (selTop !== selBottom || selLeft !== selRight)
    // What a cut would pick up: "row", "column", or "" for anything else.
    readonly property string grabKind: selKind === "row" || selKind === "column" ? selKind : ""
    readonly property bool grabbedHere: grabbed !== null && !grabbed.sheet && grabbed.tab === tab && !sheet.isConsts

    // The whole sheet copied or cut, outlined on its tab: `{tab, cut}`, or
    // null.
    readonly property var sheetMark: grabbed !== null && grabbed.sheet ? { tab: grabbed.tab, cut: true }
        : marked !== null && marked.sheet ? { tab: marked.tab, cut: marked.cut }
        : null

    // The cells last copied or cut, shown as they were selected for as long
    // as they can be pasted, until Esc or the next copy:
    // `{tab, top, left, bottom, right, text, cut, columns, rows, sheet}`, or
    // null; `columns` when whole columns were copied, marked down from their
    // headers, `rows` when whole rows were, marked from their numbers, and
    // `sheet` when the whole sheet was.
    property var marked: null
    property bool keepMark: false

    // What is outlined on this sheet: what was copied or cut, or the rows
    // or columns cut to be moved; null if nothing.
    readonly property var outline: sheetMark !== null
        ? (sheetMark.tab !== tab ? null
            : { top: 0, bottom: sheet.nrows - 1, left: 0, right: sheet.columns.length - 1,
                cut: sheetMark.cut, columns: true, rows: true })
        : grabbedHere
        ? (grabbed.rows
            ? { top: grabbed.first, bottom: grabbed.first + grabbed.count - 1,
                left: 0, right: sheet.columns.length - 1, cut: true, columns: false, rows: true }
            : { top: 0, bottom: sheet.nrows - 1,
                left: grabbed.first, right: grabbed.first + grabbed.count - 1, cut: true, columns: true, rows: false })
        : marked !== null && marked.tab === tab ? marked : null

    function isMarked(row, col) {
        return outline !== null && outlineHas(true, row) && outlineHas(false, col);
    }
    // Whether row (or column) `i` is inside the outline along that way, and
    // whether a run of it starts or ends there: lines copied one by one are
    // outlined each.
    function outlineRuns(rows) {
        var m = outline;
        if (m === null)
            return [];
        if (m.runs && m.runsRows === rows)
            return m.runs;
        return [rows ? [m.top, m.bottom] : [m.left, m.right]];
    }
    function outlineHas(rows, i) {
        return outlineRuns(rows).some(function(r) { return i >= r[0] && i <= r[1]; });
    }
    function outlineStarts(rows, i) {
        return outlineRuns(rows).some(function(r) { return i === r[0]; });
    }
    function outlineEnds(rows, i) {
        return outlineRuns(rows).some(function(r) { return i === r[1]; });
    }
    // Column `i` of what was copied, on the sheet it was copied from.
    function markedCol(m, i) {
        return m.cols ? (i < m.cols.length ? m.cols[i] : -1) : m.left + i;
    }

    // Cells cut and pasted, still on the clipboard to paste again as copies.
    property bool movedOnce: false
    // Cells copied in this window, or text on the system clipboard from
    // anywhere: another window of the app, which shares the clipboard and
    // what it remembers of a copy but not this window's mark, or another
    // program.
    readonly property bool canPaste: marked !== null || movedOnce || clipboard.canPaste

    // Whole rows waiting to go in as rows of their own, rather than blank
    // ones: cut, to be moved there, or copied, to go in as copies.
    // `{cut, count}`, or null when none are.
    // Whole rows cut on another sheet: they move here by being copied in
    // and taken out there.
    readonly property bool grabbedElsewhereRows: foreign !== null && !foreign.sheet && foreign.rows === true
        && foreign.tab !== tab && foreign.tab < tabs.length && !sheet.isConsts
        && foreign.text !== undefined && foreign.text.length > 0
    readonly property var rowsOnHand: grabbedHere && grabbed.rows
        ? { cut: true, count: grabbed.count }
        : grabbedElsewhereRows
        ? { cut: true, count: foreign.count, elsewhere: true }
        : marked !== null && marked.rows && !sheet.isConsts && marked.tab < tabs.length
            && marked.text.length > 0
        ? { cut: false, count: textRows(marked.text) }
        : null
    // The rows a block of copied text holds: what goes in is counted from
    // the text itself, which a filter may have made fewer than the rows
    // between the first and the last that were selected.
    function textRows(text) {
        var lines = text.replace(/\n$/, "").split("\n");
        return Math.max(1, lines.length);
    }
    readonly property bool grabbedElsewhereColumns: foreign !== null && !foreign.sheet && foreign.rows === false
        && foreign.tab !== tab && foreign.tab < tabs.length && !sheet.isConsts
        && foreign.text !== undefined && foreign.text.length > 0 && foreign.names !== undefined
    // The same for whole columns.
    readonly property var colsOnHand: grabbedHere && !grabbed.rows
        ? { cut: true, count: grabbed.count }
        : grabbedElsewhereColumns
        ? { cut: true, count: foreign.count, elsewhere: true }
        : marked !== null && marked.columns && !sheet.isConsts && marked.tab < tabs.length
            && marked.text.length > 0
        ? { cut: false, count: marked.cols ? marked.cols.length : marked.right - marked.left + 1 }
        : null

    // The name of what is selected, as text for a formula. It takes the
    // clipboard from any cells copied before.
    // The file name, the reference and the formula box, left to right: one
    // drag selects across all of them.
    readonly property var barTexts: [barRef, formulaField]
    // The drag, from where it was pressed to where the pointer is, in the
    // window. Within one of them it is that one's own selection.
    function pickAcross(origin, from, to) {
        var edits = barTexts;
        var a = edits.indexOf(origin);
        var b = 0;
        for (var i = 1; i < edits.length; i++)
            if (to.x >= edits[i].mapToItem(null, 0, 0).x)
                b = i;
        function at(edit, point) {
            return edit.positionAt(edit.mapFromItem(null, point.x, point.y).x, edit.topPadding + 2);
        }
        for (var k = 0; k < edits.length; k++) {
            var e = edits[k];
            if (k < Math.min(a, b) || k > Math.max(a, b))
                e.deselect();
            else if (a !== b)
                e.select(k === a ? at(e, from) : k < a ? e.length : 0,
                    k === b ? at(e, to) : k < b ? e.length : 0);
        }
    }
    function dropPick() {
        for (var i = 0; i < barTexts.length; i++)
            barTexts[i].deselect();
    }
    // Ctrl+C (Cmd+C) in the top bar: what is selected across it, or all of
    // the one with the keyboard.
    function copyPicked(edit, event) {
        if (!(event.modifiers & Qt.ControlModifier) || event.key !== Qt.Key_C)
            return;
        var parts = barTexts.map(function(e) { return e.selectedText; })
            .filter(function(t) { return t.length > 0; });
        // The box's own copy does for the box alone.
        if (edit === formulaField && parts.join("") === edit.selectedText)
            return;
        var text = parts.length > 0 ? parts.join(" ") : edit.text;
        // What is copied is text, not cells marked to be pasted.
        copyReference(text);
        event.accepted = true;
    }
    function copyReference(text) {
        clipboard.putSheet(text);
        marked = null;
        movedOnce = false;
        file.status = "Copied " + text;
        barMessage.statusShown = true;
    }

    function mark(text, cut) {
        movedOnce = false;
        // Lines picked one by one are marked each, and their columns kept
        // in order for what a paste takes from them.
        var runs = disjoint ? lineRanges : null;
        var cols = disjoint && !extraRows ? lineList() : null;
        var specs = [];
        if (cols !== null)
            cols.forEach(function(c) { specs = specs.concat(columnSpecs(tab, c, c)); });
        else if (selKind === "column")
            specs = columnSpecs(tab, selLeft, selRight);
        marked = { tab: tab, top: runs !== null && extraRows ? runs[0][0] : selTop,
                   left: runs !== null && !extraRows ? runs[0][0] : selLeft,
                   bottom: runs !== null && extraRows ? runs[runs.length - 1][1] : selBottom,
                   right: runs !== null && !extraRows ? runs[runs.length - 1][1] : selRight,
                   runs: runs, runsRows: extraRows, cols: cols,
                   text: text, cut: !!cut, columns: selKind === "column", rows: selKind === "row",
                   sheet: selKind === "all",
                   specs: specs };
        // For the other windows: whether what is on the clipboard is whole rows or columns.
        cutHold.copy = { rows: selKind === "row", columns: selKind === "column" };
    }

    // Where the rows or columns `first` to `last` are once `by` of them are
    // added before `at`, or taken away from `at` on: `[first, last]`, or null
    // if none are left.
    function shifted(first, last, at, by) {
        if (by >= 0)
            return at <= first ? [first + by, last + by] : at <= last ? [first, last + by] : [first, last];
        var end = at - by;
        var f = first < at ? first : first >= end ? first + by : at;
        var l = last < at ? last : last >= end ? last + by : at - 1;
        return l < f ? null : [f, l];
    }

    // Make an edit that adds or takes away rows at `row` or columns at
    // `col`, or neither, and keep the mark on the cells it was on.
    // A cell's bold, italic and heading level as one number: bit 0 bold, bit
    // 1 italic, the level above them. Bold and italic are the column's and
    // the row's together. A heading level is only for the lines that head
    // a block: the leftmost cell has its row's, and a header cell its
    // column's, which the header shows itself.
    function styleOf(column, row, index) {
        var c = column && column.style ? column.style : 0;
        var r = sheet.rowStyles && sheet.rowStyles[row] ? sheet.rowStyles[row] : 0;
        return ((c | r) & 3) | ((index === 0 ? (r >> 2) & 7 : 0) << 2);
    }

    // What the style bar shows and may do for the selection.
    readonly property bool canStyle: !sheet.isConsts && !sheet.why && !!sheet.columns && sheet.columns.length > 0
    readonly property bool canMark: selKind === "row" || selKind === "column" || selKind === "all"
    readonly property int selStyle: {
        if (!canStyle)
            return 0;
        if (selKind === "row")
            return sheet.rowStyles && sheet.rowStyles[selTop] ? sheet.rowStyles[selTop] : 0;
        var c = sheet.columns[selLeft];
        return canMark && c ? c.style : 0;
    }
    readonly property string selAlign: canStyle && sheet.columns[selLeft] ? sheet.columns[selLeft].align : ""

    function levelScale(level) {
        return [1, 1.35, 1.25, 1.15, 1.1, 1.05, 1][level] || 1;
    }

    // Said alignment, or numbers to the right and the rest to the left.
    function alignment(letter, numeric) {
        return letter === "c" ? Text.AlignHCenter
            : letter === "r" ? Text.AlignRight
            : letter === "l" ? Text.AlignLeft
            : numeric ? Text.AlignRight : Text.AlignLeft;
    }

    // Set the style of what is selected, from the shortcuts. `kind` is
    // "bold", "italic", "summary", "level" with `value`, or "align" with `value` one
    // of l, c, r or "" for none. A whole column's style is written in its
    // header cell and a whole row's in its leftmost cell; a block of cells
    // takes only an alignment, which is its columns'.
    // A style over several columns or rows is one step to undo.
    function setStyle(kind, value) {
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        var mark = file.undoMark();
        applyStyle(kind, value);
        file.joinSince(mark);
    }
    function applyStyle(kind, value) {
        if (sheet.isConsts || sheet.why || !(sheet.columns && sheet.columns.length))
            return;
        var cols = [];
        for (var c = selLeft; c <= selRight; c++)
            cols.push(c);
        function bits(b, i, l, m) { return (b ? 1 : 0) | (i ? 2 : 0) | (l << 2) | (m ? 32 : 0); }
        if (kind === "clear") {
            // Everything: each selected column's style, with its alignment,
            // or each selected row's. A block of cells clears its columns'.
            // A column's width goes with its style.
            if (selKind !== "row")
                setWidth(0);
            if (selKind === "row") {
                file.setRowStyle(tab, selTop, selBottom - selTop + 1, 0);
            } else {
                for (var q = 0; q < cols.length; q++)
                    if (sheet.columns[cols[q]])
                        file.setColumnStyle(tab, cols[q], "", 0);
                // The whole sheet clears its rows' as well.
                if (selKind === "all" && sheet.nrows > 0)
                    file.setRowStyle(tab, 0, sheet.nrows, 0);
            }
        } else if (kind === "align") {
            for (var k = 0; k < cols.length; k++) {
                var col = sheet.columns[cols[k]];
                if (col)
                    file.setColumnStyle(tab, cols[k], value === col.align ? "" : value, col.style);
            }
        } else if (selKind === "column" || selKind === "all") {
            for (var j = 0; j < cols.length; j++) {
                var cc = sheet.columns[cols[j]];
                if (!cc)
                    continue;
                var s = cc.style, b = s & 1, i = (s >> 1) & 1, l = (s >> 2) & 7, m = (s >> 5) & 1;
                if (kind === "bold") b = b ? 0 : 1;
                else if (kind === "italic") i = i ? 0 : 1;
                else if (kind === "summary") m = m ? 0 : 1;
                else l = l === value ? 0 : value;
                file.setColumnStyle(tab, cols[j], cc.align, bits(b, i, l, m));
            }
        } else if (selKind === "row") {
            var first = sheet.rowStyles && sheet.rowStyles[selTop] ? sheet.rowStyles[selTop] : 0;
            var b2 = first & 1, i2 = (first >> 1) & 1, l2 = (first >> 2) & 7, m2 = (first >> 5) & 1;
            if (kind === "bold") b2 = b2 ? 0 : 1;
            else if (kind === "italic") i2 = i2 ? 0 : 1;
            else if (kind === "summary") m2 = m2 ? 0 : 1;
            else l2 = l2 === value ? 0 : value;
            file.setRowStyle(tab, selTop, selBottom - selTop + 1, bits(b2, i2, l2, m2));
        }
    }

    function keeping(row, col, edit) {
        if (selectionHidesRows())
            return;
        var m = marked;
        var rows = sheet.nrows, cols = sheet.columns.length;
        keepMark = true;
        edit();
        keepMark = false;
        shiftFolds("rows", row, sheet.nrows - rows);
        shiftFolds("cols", col, sheet.columns.length - cols);
        if (m === null || m.tab !== tab)
            return;
        // Lines copied one by one are let go once lines come or go.
        if (m.runs && (sheet.nrows !== rows || sheet.columns.length !== cols)) {
            marked = null;
            return;
        }
        if (m.runs)
            return;
        var v = shifted(m.top, m.bottom, row, sheet.nrows - rows);
        var h = shifted(m.left, m.right, col, sheet.columns.length - cols);
        marked = v === null || h === null ? null
            : { tab: m.tab, top: v[0], left: h[0], bottom: v[1], right: h[1], text: m.text, cut: m.cut, columns: m.columns, rows: m.rows, sheet: m.sheet, specs: m.specs };
    }

    // Paste `text` with `put`, keeping the mark if it is what was copied.
    // A paste adds rows only at the end, unless it makes room at `row` or
    // `col`.
    function pasteWith(text, put, row, col) {
        if (marked !== null && marked.text !== text)
            marked = null;
        var cut = marked !== null && marked.cut;
        var problem = "";
        keeping(row === undefined ? sheet.nrows : row, col === undefined ? sheet.columns.length : col,
                function() { problem = put() || ""; });
        // A paste that was refused says why, and what was cut is still cut.
        if (problem.length > 0) {
            errorDialog.say(problem);
            return false;
        }
        // Cells that were cut have gone to where they were pasted; pasted
        // again, they are copies.
        if (cut) {
            marked = null;
            cutHold.copy = null;
            movedOnce = true;
        }
        return true;
    }

    // `base` made free of the names `taken` with `_001`, `_002`..., and
    // then taken.
    function copyName(base, taken) {
        base = base.replace(/_\d{3}$/, "");
        var n = 1, name;
        do {
            name = base + "_" + ("00" + n).slice(-3);
            n++;
        } while (taken[name]);
        taken[name] = true;
        return name;
    }

    // The name offered for a new column going in as column `at` (-1 for the
    // end), from the one to its left: the next letters on if that is
    // lettered and they are free (B after A, AA after Z), else its name made
    // free with `_001`, `_002`... Put in before the first column there is none to its
    // left, so it is the name of the column it goes before that is made free
    // the same way.
    function suggestedColumnName(at) {
        var cols = sheet.columns;
        if (sheet.isConsts || cols.length === 0)
            return "";
        var taken = namesTaken(-1, -1);
        if (at === 0)
            return copyName(cols[0].name, taken);
        var name = cols[at < 0 ? cols.length - 1 : Math.min(at, cols.length) - 1].name;
        // Only the very next letters, and only if free: put in before B,
        // the next after A is B itself, so it is A made free instead.
        for (var i = 0; i + 1 < maxLetterColumns; i++) {
            if (columnLetters(i) === name && !taken[columnLetters(i + 1)])
                return columnLetters(i + 1);
        }
        return copyName(name, taken);
    }

    // Whole columns of another place are pasted with the whole sheet selected.
    function columnsOnSheet(text) {
        return selKind === "all" && !sheet.isConsts && marked !== null && marked.columns
            && marked.text === text && marked.tab < tabs.length;
    }

    // The name a column copied from sheet `tabFrom` is given where `taken`
    // are the names there: its own if it came from another sheet and no
    // column has it, otherwise a copy's.
    function pastedName(from, tabFrom, taken) {
        if (tabFrom !== tab && !taken[from]) {
            taken[from] = true;
            return from;
        }
        return copyName(from, taken);
    }

    // The names of this sheet's columns, but for `first` to `last`.
    function namesTaken(first, last) {
        var taken = {};
        for (var c = 0; c < sheet.columns.length; c++)
            if (c < first || c > last)
                taken[sheet.columns[c].name] = true;
        return taken;
    }

    // Columns pasted onto one column past the last are added for them, as
    // rows are: named as those they were copied from.
    function growColumns(text, t) {
        if ((selKind !== "column" && !columnsOnSheet(text)) || t[1] !== t[3])
            return "";
        var width = text.split("\n")[0].split("\t").length;
        var need = t[1] + width - sheet.columns.length;
        var m = marked !== null && marked.text === text && marked.columns && marked.tab < tabs.length ? marked : null;
        var taken = namesTaken(-1, -1);
        var names = [];
        for (var i = width - need; i < width; i++) {
            var from = m !== null ? tabs[m.tab].columns[markedCol(m, i)] : null;
            names.push(from ? pastedName(from.name, m.tab, taken) : copyName("Column", taken));
        }
        var end = sheet.columns.length;
        for (var k = 0; k < names.length; k++) {
            var problem = file.insertColumn(tab, end + k, names[k]);
            if (problem.length > 0)
                return problem;
        }
        return "";
    }

    // Columns copied and pasted onto others take their names too, each made
    // free with `_001`, `_002`...
    function pastedColumns() {
        var m = marked;
        var whole = selKind === "all";
        if (m === null || !m.columns || (selKind !== "column" && !whole) || m.tab >= tabs.length
            || (m.tab === tab && m.left === selLeft))
            return;
        var count = Math.min(m.cols ? m.cols.length : m.right - m.left + 1, whole ? sheet.columns.length : selRight - selLeft + 1);
        var at = whole ? 0 : selLeft;
        var taken = namesTaken(at, at + count - 1);
        var names = [];
        for (var i = 0; i < count; i++) {
            var from = tabs[m.tab].columns[markedCol(m, i)];
            if (!from)
                return;
            names.push(pastedName(from.name, m.tab, taken));
        }
        // A name may be one another of these columns has now: each is
        // first given a name no column has, then its own.
        var spare = namesTaken(-1, -1);
        for (var k = 0; k < names.length; k++)
            spare[names[k]] = true;
        var steps = [];
        for (var j = 0; j < names.length; j++)
            if (sheet.columns[at + j].name !== names[j])
                steps.push([at + j, copyName("Pasting", spare), names[j]]);
        keeping(sheet.nrows, sheet.columns.length, function() {
            for (var pass = 1; pass <= 2; pass++) {
                for (var i = 0; i < steps.length; i++) {
                    var problem = file.renameColumn(tab, steps[i][0], steps[i][pass]);
                    if (problem.length > 0) {
                        errorDialog.say(problem);
                        return;
                    }
                }
            }
        });
    }

    // After rows are pasted onto one row, or columns onto one column, they
    // are what is selected.
    function selectPasted(text) {
        if (selKind === "column" && selLeft === selRight) {
            var width = text.split("\n")[0].split("\t").length;
            curCol = selLeft;
            anchorCol = Math.min(sheet.columns.length - 1, selLeft + width - 1);
        }
        pastedColumns();
        if (selKind !== "row" || selTop !== selBottom)
            return;
        var top = selTop;
        curRow = top;
        anchorRow = Math.min(sheet.nrows - 1, top + text.split("\n").length - 1);
        showRow(anchorRow);
    }

    // Scroll to `row` once the list has been put back where it was after an
    // edit that added rows.
    function showRow(row) {
        Qt.callLater(function() { win.showPlace(posOf(row)); });
    }


    // Cut: whole rows or columns are picked up to be moved; cells are copied
    // and stay as they are until the next paste, which moves them.
    // One cell of a formula column, which stands for the whole column.
    readonly property bool formulaCell: !sheet.isConsts && hasCursor
        && selTop === selBottom && selLeft === selRight
        && !!sheet.columns[curCol] && sheet.columns[curCol].computed

    function cutSelection() {
        // A formula column always has its formula: there is nothing to cut.
        if (formulaCell)
            return;
        // Lines picked one by one are copied, not cut, as in Excel.
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        // Nothing read-only is cut: it is copied, and the bar says so (D208).
        var why = readOnlyWhy();
        if (why.length > 0) {
            copySelection();
            file.status = "Copied, not cut. " + why;
            return;
        }
        notice = "";
        // A whole sheet is picked up, to be moved to where it is pasted.
        if (selKind === "all" && !sheet.isConsts) {
            copySelection();
            marked = null;
            grabbed = { tab: tab, sheet: true };
            return;
        }
        var kind = grabKind;
        if (kind === "" && !sheet.isConsts) {
            grabbed = null;
            cutHold.grab = null;
            var text = file.cutCells(tab, selTop, selLeft, selBottom, selRight);
            mark(text, true);
            clipboard.put(text);
            return;
        }
        copySelection();
        var picked = marked !== null ? marked.text : "";
        // Rows and columns picked up are outlined dashed, to be moved.
        if (kind !== "")
            marked = null;
        if (kind === "row")
            grabbed = { tab: tab, rows: true, first: selTop, count: selBottom - selTop + 1, text: picked };
        else if (kind === "column")
            grabbed = { tab: tab, rows: false, first: selLeft, count: selRight - selLeft + 1, text: picked,
                        names: sheet.columns.slice(selLeft, selRight + 1).map(function(c) { return c.name; }),
                        formulas: sheet.columns.slice(selLeft, selRight + 1).map(function(c) { return c.computed ? c.formula : ""; }),
                        specs: columnSpecs(tab, selLeft, selRight) };
        else
            clearSelection();
        cutHold.grab = grabbed;
    }

    // A column dragged by its header (gui-precedents): the columns taken,
    // `{first, count, gap}`, `gap` being the place between columns it would
    // land in, 0 to the number of columns; or null.
    property var colDrag: null
    // Where the pointer is in the grid's window, along its width, while a
    // column is dragged: the grid scrolls when it comes near either edge.
    property real colDragViewX: 0
    Timer {
        interval: 30
        repeat: true
        running: win.colDrag !== null
        onTriggered: {
            var edge = Math.min(56, hflick.width / 4);
            var vx = win.colDragViewX;
            var by = vx < edge ? -(edge - vx) / 3 : vx > hflick.width - edge ? (vx - (hflick.width - edge)) / 3 : 0;
            if (by === 0)
                return;
            var max = Math.max(0, hflick.contentWidth - hflick.width);
            var to = Math.max(0, Math.min(max, hflick.contentX + by));
            if (to === hflick.contentX)
                return;
            hflick.contentX = to;
            // The pointer is still, but the columns under it are not.
            win.hoverColumnDrag(vx + to);
        }
    }
    function beginColumnDrag(i) {
        var several = selKind === "column" && i >= selLeft && i <= selRight;
        var first = several ? selLeft : i;
        var count = several ? selRight - selLeft + 1 : 1;
        commitEditing();
        colDrag = { first: first, count: count, gap: first };
    }
    // `x` is the pointer's place along the header row, gutter included: the
    // gap is the one nearest, the middle of a column being where it changes.
    function hoverColumnDrag(x) {
        if (!colDrag)
            return;
        colDragViewX = x - hflick.contentX;
        var edge = gutterWidth, gap = sheet.columns.length;
        for (var c = 0; c < sheet.columns.length; c++) {
            var w = colWidths[c] || 0;
            if (x < edge + w / 2) {
                gap = c;
                break;
            }
            edge += w;
        }
        colDrag = { first: colDrag.first, count: colDrag.count, gap: gap };
    }
    // Where the landing mark stands: the left edge of the gap.
    function gapX(gap) {
        var x = gutterWidth;
        for (var c = 0; c < gap; c++)
            x += colWidths[c] || 0;
        return x;
    }
    function dropColumns() {
        var d = colDrag;
        colDrag = null;
        if (!d || (d.gap >= d.first && d.gap <= d.first + d.count))
            return;
        var to = d.gap < d.first ? d.gap : d.gap - d.count;
        var problem = file.moveColumns(tab, d.first, d.count, to);
        if (problem.length > 0) {
            notice = problem;
            return;
        }
        anchorRow = Math.max(0, sheet.nrows - 1);
        anchorCol = to + d.count - 1;
        curRow = 0;
        curCol = to;
        byRow = false;
        byCol = true;
    }

    // Put what was cut down where the selection is. It lands on the selected
    // row or column, and those in between close up.
    function dropGrabbed() {
        var g = grabbed;
        grabbed = null;
        var target = g.rows ? selTop : selLeft;
        if (target >= g.first && target < g.first + g.count)
            return;
        var to = target < g.first ? target : target - g.count + 1;
        var problem = g.rows ? file.moveRows(tab, g.first, g.count, to)
                             : file.moveColumns(tab, g.first, g.count, to);
        if (problem.length > 0) {
            notice = problem;
            return;
        }
        if (g.rows) {
            anchorCol = Math.max(0, sheet.columns.length - 1);
            anchorRow = to + g.count - 1;
            curCol = 0;
            curRow = to;
            byRow = true;
            byCol = false;
        } else {
            anchorRow = Math.max(0, sheet.nrows - 1);
            anchorCol = to + g.count - 1;
            curRow = 0;
            curCol = to;
            byRow = false;
            byCol = true;
        }
    }

    function copySelection() {
        grabbed = null;
        cutHold.grab = null;
        var text;
        // Lines picked one by one go together, in order, as one block.
        if (disjoint) {
            text = file.copyLines(tab, extraRows, lineList().join(","));
            mark(text);
            clipboard.put(text);
            return;
        }
        if (sheet.isConsts) {
            var lines = [];
            for (var r = selTop; r <= selBottom; r++) {
                var parts = [];
                for (var c = selLeft; c <= selRight; c++)
                    parts.push(sheet.rows[r][c].d);
                lines.push(parts.join("\t"));
            }
            text = lines.join("\n");
        } else {
            text = file.copyBlock(tab, selTop, selLeft, selBottom, selRight);
        }
        mark(text);
        clipboard.put(text);
    }

    function clearSelection() {
        if (refusedEdit())
            return;
        if (disjoint) {
            var undo = file.undoMark();
            var maxRow = Math.max(0, sheet.nrows - 1), maxCol = Math.max(0, sheet.columns.length - 1);
            var runs = lineRanges, rows = extraRows;
            keeping(0, 0, function() {
                runs.forEach(function(r) {
                    if (rows)
                        file.clearCells(tab, r[0], 0, r[1], maxCol);
                    else
                        file.clearCells(tab, 0, r[0], maxRow, r[1]);
                });
            });
            file.joinSince(undo);
            return;
        }
        if (clearsDeclaration()) {
            var step = file.undoMark(), runs = selRuns();
            var formatted = selCols().some(function(c) { return !!sheet.columns[c].format; });
            for (var k = 0; k < runs.length; k++) {
                file.setColumnTypes(tab, runs[k][0], runs[k][1] - runs[k][0] + 1, "");
                if (formatted)
                    file.setColumnFormat(tab, runs[k][0], runs[k][1] - runs[k][0] + 1, "");
            }
            file.joinSince(step);
            return;
        }
        if (!sheet.isConsts)
            keeping(0, 0, function() { file.clearCells(tab, selTop, selLeft, selBottom, selRight); });
    }

    // Clearing columns that hold no values, and have a type, unit or format
    // set, takes those off instead: the second clear, after the first
    // emptied them.
    function clearsDeclaration() {
        if (sheet.isConsts || sheet.paged || disjoint)
            return false;
        var cols = selCols(), set = false;
        for (var i = 0; i < cols.length; i++) {
            var col = sheet.columns[cols[i]];
            if (!col || col.computed)
                return false;
            for (var r = 0; r < sheet.nrows; r++) {
                var cell = sheet.rows[r][cols[i]];
                if (cell && (cell.s || cell.d))
                    return false;
            }
            set = set || col.declared || !!col.format || !!col.unit;
        }
        return set;
    }

    // Where a paste goes: `[top, left, bottom, right]`. One whole row takes
    // several rows, and one whole column several columns, as one cell takes
    // a block: from there on, at their own size.
    function pasteTarget(text) {
        // Whole columns pasted onto a whole sheet go in from its corner.
        if (columnsOnSheet(text))
            return [0, 0, 0, 0];
        if (selKind === "row" && selTop === selBottom && text.indexOf("\n") >= 0)
            return [selTop, selLeft, selTop, selLeft];
        if (selKind === "column" && selLeft === selRight && text.split("\n")[0].indexOf("\t") >= 0)
            return [selTop, selLeft, selTop, selLeft];
        // Columns are pasted whole: rows past the sheet's last are added.
        if (selKind === "column" && (text.indexOf("\n") >= 0 || text.indexOf("\t") >= 0))
            return [selTop, selLeft, Math.max(selBottom, selTop + text.split("\n").length - 1), selRight];
        return [selTop, selLeft, selBottom, selRight];
    }

    // A view of a file: its own columns are fixed and formula columns go
    // among them.
    readonly property bool frameSheet: !sheet.isConsts && !sheet.view && (sheet.why || "").length > 0

    // The sheet shown, copied in just after it and shown.
    function duplicateShownSheet() {
        if (sheet.isConsts || tabs.length === 0)
            return;
        var at = tab;
        var problem = file.duplicateSheet(at);
        if (problem.length > 0)
            errorDialog.say(problem);
        else
            switchTab(at + 1);
    }

    // The sheet shown moved one place left or right.
    function moveShownSheet(by) {
        if (!sheet.isConsts)
            dropTab(tab, tab + by);
    }

    // A sheet's tab dragged to a new place: sheet `from` becomes sheet `to`.
    // The sheet shown stays the sheet shown, wherever it has gone to, and the
    // constants stay last, as a sheet of their own.
    function dropTab(from, to) {
        if (from === to || from < 0 || to < 0 || from >= tabs.length || to >= tabs.length
                || tabs[from].isConsts || tabs[to].isConsts)
            return;
        applySource();
        var shown = tab === from ? to
            : from < tab && to >= tab ? tab - 1
            : from > tab && to <= tab ? tab + 1
            : tab;
        var problem = file.moveSheet(from, to);
        if (problem.length > 0) {
            errorDialog.say(problem);
            return;
        }
        if (shown !== tab)
            switchTab(shown);
    }

    function pasteSelection() {
        notice = "";
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        if (!pasteFits) {
            notice = pasteFitsNot;
            return;
        }
        if (grabbedHere) {
            dropGrabbed();
            return;
        }
        // A whole sheet cut is moved to where the sheet selected is.
        if (grabbed !== null && grabbed.sheet) {
            var g = grabbed;
            grabbed = null;
            if (selKind !== "all" || sheet.isConsts || g.tab === tab)
                return;
            var to = tab;
            var moved = file.moveSheet(g.tab, to);
            if (moved.length > 0) {
                errorDialog.say(moved);
                return;
            }
            switchTab(to);
            selectAll();
            return;
        }
        // Columns go in among a file's own, which take no edit themselves.
        if (!(handCols && frameSheet) && refusedEdit())
            return;
        // Rows or columns cut on another sheet go in before the selection
        // and are taken out there.
        if (rowsOnHand !== null && rowsOnHand.elsewhere) {
            insertRowsOnHand(false);
            return;
        }
        if (colsOnHand !== null && (colsOnHand.elsewhere || frameSheet)) {
            insertColumnsOnHand(false);
            return;
        }
        grabbed = null;
        var text = clipboard.take();
        // The paste and the names it gives columns are undone as one.
        var mark = file.undoMark();
        if (text.length === 0)
            return;
        // A whole sheet copied onto another whole sheet makes it a copy.
        var m = marked;
        if (m !== null && m.sheet && m.text === text && selKind === "all" && m.tab !== tab
            && m.tab < tabs.length && !tabs[m.tab].isConsts && !sheet.isConsts) {
            var problem = "";
            keeping(0, 0, function() { problem = file.pasteSheet(m.tab, tab); });
            if (problem.length > 0)
                errorDialog.say(problem);
            selectAll();
            return;
        }
        // Whole columns pasted onto whole columns take their type, unit and
        // format with them.
        var carried = m !== null && m.columns && m.text === text && selKind === "column"
            && m.specs !== undefined ? m.specs : [];
        var first = selLeft;
        if (pasteWith(text, function() {
            var t = pasteTarget(text);
            if (!sheet.isConsts)
                return growColumns(text, t) || file.pasteCells(tab, t[0], t[1], t[2], t[3], text);
            if (curCol === 1)
                file.setConst(curRow, text.split("\n")[0]);
        })) {
            selectPasted(text);
            if (carried.length > 0)
                keeping(sheet.nrows, sheet.columns.length, function() {
                    applySpecs(carried, first, Math.min(carried.length, sheet.columns.length - first), true);
                });
        }
        file.joinSince(mark);
    }

    // Paste what the copied cells showed, not their formulas.
    function pasteValues() {
        notice = "";
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        if (!pasteFits) {
            notice = pasteFitsNot;
            return;
        }
        if (refusedEdit())
            return;
        grabbed = null;
        var text = clipboard.take();
        // The paste and the names it gives columns are undone as one.
        var mark = file.undoMark();
        if (text.length > 0 && !sheet.isConsts && pasteWith(text, function() {
                var t = pasteTarget(text);
                return growColumns(text, t) || file.pasteValues(tab, t[0], t[1], t[2], t[3], text);
            }))
            selectPasted(text);
        file.joinSince(mark);
    }

    // Paste what was copied turned about: its rows as columns.
    // Several cells copied or cut, to be turned about onto cells: put down
    // from the one selected, or the corner of a block.
    // Not when any of them is in a formula column.
    // Text from another window or program has no mark here to say what it
    // is, so it is tried: a paste that cannot be made says why.
    readonly property bool canTranspose: selKind === "cells" && !sheet.isConsts
        && (marked !== null
            ? (marked.top !== marked.bottom || marked.left !== marked.right)
                && !spansFormula(marked)
            : clipboard.canPaste)

    // Values, not when the cells were in a formula column, or are put in one.
    // Whole rows or columns waiting go only onto whole rows or columns, as
    // many as are selected, and nothing else goes onto those.
    readonly property bool handRows: rowsOnHand !== null
        || (marked === null && grabbed === null && cutHold.copy !== null && cutHold.copy.rows)
    readonly property bool handCols: colsOnHand !== null
        || (marked === null && grabbed === null && cutHold.copy !== null && cutHold.copy.columns)
    readonly property bool pasteFits: (!handRows || selKind === "row") && (!handCols || selKind === "column")
    readonly property string pasteFitsNot: handRows ? "Whole rows paste onto whole rows."
        : "Whole columns paste onto whole columns."
    readonly property bool canPasteValues: canPaste && !formulaCell && pasteFits
        && !(marked !== null && spansFormula(marked))

    function spansFormula(m) {
        var from = m.tab < tabs.length ? tabs[m.tab] : null;
        if (!from || from.isConsts)
            return false;
        for (var i = 0; m.cols ? i < m.cols.length : i <= m.right - m.left; i++) {
            var c = markedCol(m, i);
            if (from.columns[c] && from.columns[c].computed)
                return true;
        }
        return false;
    }

    // What whole columns are declared as, to go with them when they are
    // pasted: for each, its type with its unit and format as the type line
    // writes them, `Mass[g; .1f]`, or empty where it has no type.
    function columnSpecs(t, left, right) {
        var out = [];
        for (var c = left; c <= right; c++) {
            var col = t < tabs.length ? tabs[t].columns[c] : null;
            out.push(col && !col.computed && col.type.length > 0
                ? col.type + (col.format ? "[" + col.format + "]" : "") : "");
        }
        return out;
    }

    // Declare `count` columns from `at` as `specs` say, in turn over again
    // if there are more columns than specs. A calculated column is its
    // formula, and keeps its own type; `columns` ones just put in are new.
    // An empty spec leaves a column as it is, or with `clear` makes it take
    // its type from its cells again. `computedToo` is for a format alone, which
    // a calculated column takes as any does: its formula is not touched.
    function applySpecs(specs, at, count, existing, clear, computedToo) {
        // Which columns are calculated is read before the first is changed:
        // each change calculates the sheet again, and what `sheet.columns`
        // holds after it is not to be relied on for the rest.
        var skip = [];
        for (var k = 0; k < count; k++) {
            var col = existing ? sheet.columns[at + k] : null;
            skip.push(existing && (!col || (col.computed && !computedToo)));
        }
        // Columns side by side that are to have the same spec go in one step.
        var i = 0;
        while (i < count && specs.length > 0) {
            var spec = specs[i % specs.length];
            if (skip[i] || (spec.length === 0 && !clear)) {
                i++;
                continue;
            }
            var run = 1;
            while (i + run < count && !skip[i + run] && specs[(i + run) % specs.length] === spec)
                run++;
            file.setColumnTypes(tab, at + i, run, spec);
            i += run;
        }
    }

    // The columns copied or cut here, to have their type, unit and format
    // pasted without their values.
    readonly property var specsOnHand: marked !== null && marked.columns && !sheet.isConsts
        && marked.tab < tabs.length && marked.specs !== undefined && marked.specs.length > 0
        ? marked.specs : null
    readonly property bool canPasteFormat: selKind === "column" && specsOnHand !== null

    // Paste the type, unit and format of the columns copied onto those selected.
    function pasteFormat() {
        notice = "";
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        if (refusedEdit() || specsOnHand === null)
            return;
        grabbed = null;
        var specs = specsOnHand;
        var count = selLeft === selRight ? specs.length : selRight - selLeft + 1;
        count = Math.min(count, sheet.columns.length - selLeft);
        var mark = file.undoMark();
        keeping(sheet.nrows, sheet.columns.length, function() { applySpecs(specs, selLeft, count, true, true, true); });
        file.joinSince(mark);
    }

    function pasteTransposed() {
        notice = "";
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        if (refusedEdit())
            return;
        grabbed = null;
        var text = clipboard.take();
        if (text.length > 0 && !sheet.isConsts)
            pasteWith(text, function() { return file.pasteTransposed(tab, selTop, selLeft, selBottom, selRight, text); });
    }

    // Cells copied or cut here can be pasted as a reference to them, in a
    // sheet's data cells or in a formula column.
    // From another window it is the app's memory of the last copy that says,
    // when the paste is made, whether there are cells to refer to.
    readonly property bool canPasteReference: selKind !== "all" && !sheet.isConsts
        && (marked !== null
            ? marked.tab < tabs.length && !tabs[marked.tab].isConsts
            : clipboard.canPaste)

    // Paste a live reference to what was copied, not its values (D210).
    function pasteReference() {
        notice = "";
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        if (refusedEdit())
            return;
        grabbed = null;
        var text = clipboard.take();
        if (text.length > 0 && !sheet.isConsts)
            pasteWith(text, function() { return file.pasteReference(tab, selTop, selLeft, selBottom, selRight, text, selKind === "row", selKind === "column"); });
    }

    // A new sheet beside the one shown: asked for by name.
    function newSheet(after) {
        var here = sheet.isConsts || tabs.length === 0 ? snap.sheets.length : tab;
        promptDialog.ask("sheet", after ? here + 1 : here);
    }

    // Asked first: a sheet goes with all its cells.
    function deleteSheet() {
        if (sheet.isConsts || tabs.length === 0)
            return;
        stopEditing();
        deleteSheetDialog.open();
    }

    function deleteSheetNow() {
        if (sheet.isConsts || tabs.length === 0)
            return;
        notice = file.deleteSheet(tab);
        if (notice.length > 0)
            return;
        // On the sheet that took its place, the whole of it.
        switchTab(Math.min(tab, tabs.length - 1));
        if (!sheet.isConsts)
            selectAll();
    }

    // A constant is deleted from the Constants sheet, asked first: a
    // formula that reads it is left showing an error.
    property int constGone: -1
    function deleteConstant() {
        if (!sheet.isConsts || curRow < 0 || curRow >= sheet.nreal)
            return;
        stopEditing();
        constGone = curRow;
        deleteConstDialog.open();
    }

    function deleteConstantNow() {
        if (!sheet.isConsts || constGone < 0 || constGone >= sheet.nreal)
            return;
        var at = constGone;
        notice = file.deleteConst(at);
        if (notice.length > 0)
            return;
        // The Constants sheet is gone with its last constant.
        if (sheet.isConsts)
            selectCell(Math.min(at, sheet.nrows - 1), 0, false);
    }

    function deleteAllConstants() {
        stopEditing();
        deleteAllConstsDialog.open();
    }

    function deleteAllConstantsNow() {
        file.deleteAllConsts();
        if (tabs.length > 0 && sheet.isConsts)
            switchTab(0);
    }

    function deleteColumns() {
        if (sheet.isConsts)
            return;
        // Columns picked one by one go from the last, in one step.
        if (disjoint && !extraRows) {
            var runs = lineRanges, undo = file.undoMark();
            for (var k = runs.length - 1; k >= 0 && notice.length === 0; k--) {
                var r = runs[k];
                keeping(0, r[0], function() { notice = file.deleteColumns(tab, r[0], r[1] - r[0] + 1); });
            }
            file.joinSince(undo);
            if (notice.length === 0)
                selectLine(false, Math.min(runs[0][0], sheet.columns.length - 1), false);
            return;
        }
        var col = selLeft, count = selRight - selLeft + 1;
        var whole = selKind === "column";
        keeping(0, col, function() { notice = file.deleteColumns(tab, col, count); });
        if (notice.length > 0)
            return;
        // On the column that took their place: the whole of it, if whole
        // columns were deleted.
        if (whole)
            selectLine(false, col, false);
        else
            selectCell(curRow, col, false);
    }

    // Open a picker beside the head of the first selected column.
    // The format of the selected columns, or of the constants' values.
    function setFormatOf(text) {
        if (sheet.isConsts)
            return file.setConstFormat(text);
        var runs = selRuns(), undo = file.undoMark(), problem = "";
        for (var k = 0; k < runs.length && problem.length === 0; k++)
            problem = file.setColumnFormat(tab, runs[k][0], runs[k][1] - runs[k][0] + 1, text);
        file.joinSince(undo);
        offerUnits();
        return problem;
    }
    function setColumnsGeneral() {
        var runs = selRuns(), undo = file.undoMark(), problem = "";
        for (var k = 0; k < runs.length && problem.length === 0; k++)
            problem = file.setColumnsGeneral(tab, runs[k][0], runs[k][1] - runs[k][0] + 1);
        file.joinSince(undo);
        offerUnits();
        if (problem.length > 0)
            errorDialog.say(problem);
    }
    // `Fix type` for column `c`, or if it is declared `Clear type`.
    function toggleDeclared(c) {
        var column = sheet.columns[c];
        if (!column || (!column.declared && !column.type))
            return;
        var problem = "";
        if (column.declared)
            file.setColumnTypes(tab, c, 1, "");
        else
            problem = file.setColumnsGeneral(tab, c, 1);
        offerUnits();
        if (problem.length > 0)
            errorDialog.say(problem);
    }
    // Ask about cells that a change of type, unit or format leaves behind,
    // once the change, which may be made in two steps, is done.
    function offerUnits() {
        Qt.callLater(function() {
            var question = file.unitQuestion();
            if (question.length > 0)
                unitsDialog.ask(question);
        });
    }
    function checkFormatOf(text) {
        if (sheet.isConsts)
            return file.checkConstFormat(text);
        var runs = selRuns(), problem = "";
        for (var k = 0; k < runs.length && problem.length === 0; k++)
            problem = file.checkColumnFormat(tab, runs[k][0], runs[k][1] - runs[k][0] + 1, text);
        return problem;
    }
    function pickFor(popup) {
        var head = headCells.itemAt(selLeft);
        if (head)
            popup.show(selLeft, head);
    }

    // F4: open the Set panels of the selected columns in turn, filter, type, unit,
    // then format, and round again; Shift+F4 goes the other way. The
    // one open is closed as the next opens, and a panel that is not open to this
    // selection (format before there is a type, filter for several columns, format
    // for a type that takes none) is passed by.
    readonly property var metaPanels: ["filter", "type", "unit", "format"]
    function metaPanel(kind) {
        return kind === "type" ? typePopup : kind === "unit" ? unitPopup
            : kind === "format" ? formatPopup : columnPopup;
    }
    function metaAvailable(kind) {
        if (sheet.columns.length === 0 || !headCells.itemAt(selLeft))
            return false;
        // The constants take a format for their values and nothing else.
        if (sheet.isConsts)
            return kind === "format" && allFormattable();
        if (kind === "filter")
            return selLeft === selRight && !disjoint;
        if (kind === "unit")
            return unitOpen();
        if (kind !== "format")
            return true;
        return true;
    }
    // Next, from the type panel to the unit panel for a quantity, else to the
    // format; from the unit panel to the format. One that is not open to the
    // selection is passed by.
    function nextMeta(from) {
        var kind = from === "type" && typePopup.now() === "Quantity" ? "unit" : "format";
        closeMeta();
        if (metaAvailable(kind))
            pickFor(metaPanel(kind));
    }
    function cycleMeta(dir) {
        // With more than one panel open, F4 moves the focus between them
        // instead, in the same order, and leaves them all open.
        var open = [], held = -1;
        for (var q = 0; q < metaPanels.length; q++) {
            var panel = metaPanel(metaPanels[q]);
            if (panel.visible) {
                if (panel.activeFocus)
                    held = open.length;
                open.push(panel);
            }
        }
        if (open.length > 1) {
            open[((held < 0 ? (dir > 0 ? -1 : 0) : held) + dir + open.length) % open.length].focusField();
            return;
        }
        var at = -1;
        for (var i = 0; i < metaPanels.length; i++) {
            if (metaPanel(metaPanels[i]).visible)
                at = i;
        }
        var n = metaPanels.length;
        for (var step = 1; step <= n; step++) {
            var k = at < 0 ? (dir > 0 ? step - 1 : n - step) : ((at + dir * step) % n + n) % n;
            var kind = metaPanels[k];
            if (!metaAvailable(kind))
                continue;
            for (var j = 0; j < n; j++)
                if (metaPanel(metaPanels[j]).visible)
                    metaPanel(metaPanels[j]).close();
            if (kind === "filter")
                columnPopup.openFor(selLeft, headCells.itemAt(selLeft));
            else
                pickFor(metaPanel(kind));
            return;
        }
    }

    // The type the selected columns all have, if there is one, and for
    // quantities their unit, `Mass[g]`: with `declared`, only if each is
    // declared as it.
    function sharedSpec(declared) {
        var found = "", cols = selCols();
        for (var i = 0; i < cols.length; i++) {
            var column = sheet.columns[cols[i]];
            if (!column || (declared && !column.declared))
                return "";
            var spec = column.type + (isQuantityType(column.type) && column.unit ? "[" + column.unit + "]" : "");
            if (i > 0 && spec !== found)
                return "";
            found = spec;
        }
        return found;
    }

    // Whether the sheet shown has a column of money, which is when the
    // footer says what the rates are as of.
    readonly property bool sheetHasMoney: {
        var cols = sheet.columns || [];
        for (var i = 0; i < cols.length; i++)
            if (cols[i].type === "Currency")
                return true;
        return false;
    }
    // Whether a column type is a quantity: `Quantity`, or a kind of one.
    property var quantityNames: file.quantityTypes().split("\n")
    function isQuantityType(type) {
        return quantityNames.indexOf(type) >= 0;
    }

    // The steps of setting a column go in order, its type, its unit and then its format.
    // `Set unit…` waits for a declared type that is a quantity, but not money.
    // `Set format…` is always open; an undeclared column is offered `general` only.
    function unitOpen() {
        var spec = sharedSpec(true);
        var at = spec.indexOf("[");
        var type = at < 0 ? spec : spec.substring(0, at);
        // Money is not a quantity as the others are: its currency is its type.
        return !sheet.isConsts && isQuantityType(type) && type !== "Currency";
    }
    function allFormattable() {
        // The constants: their Value column.
        if (sheet.isConsts)
            return selLeft === 2 && selRight === 2 && sheet.nrows > 0;
        var cols = selCols();
        for (var q = 0; q < cols.length; q++) {
            var c = cols[q];
            var column = sheet.columns[c];
            // A type the column was declared, or has from its cells; one that
            // is not declared takes only `general`, where it is Any or
            // numeric. A format it has already can still be cleared.
            if (!column || (column.declared && !column.type))
                return false;
            if (!column.declared && !column.format
                    && file.checkColumnFormat(tab, c, 1, "general").length > 0)
                return false;
            // Any type is shown the Formats pane: a format that does not read
            // for it is refused there.
        }
        return true;
    }

    // Whether a calculated column is among the columns selected.
    function anyComputed() {
        if (disjoint && !extraRows)
            return lineList().some(function(c) { return sheet.columns[c] && sheet.columns[c].computed; });
        for (var c = selLeft; c <= selRight; c++) {
            if (sheet.columns[c] && sheet.columns[c].computed)
                return true;
        }
        return false;
    }

    function anyDeclared() {
        return selCols().some(function(c) { return sheet.columns[c] && sheet.columns[c].declared; });
    }

    // Declare the selected columns as `type`, or with none leave them to
    // take their type from their cells.
    function setColumnTypes(type) {
        if (sheet.isConsts)
            return;
        var runs = selRuns(), undo = file.undoMark();
        for (var k = 0; k < runs.length; k++)
            file.setColumnTypes(tab, runs[k][0], runs[k][1] - runs[k][0] + 1, type);
        file.joinSince(undo);
        offerUnits();
    }

    // The menu a right-click opens, from the keyboard: for the selection as
    // it is, below the cell the cursor is in.
    // The whole sheet's menu, above its tab.
    function sheetMenu() {
        var tabItem = tabRepeater.itemAt(tab);
        if (tabItem) {
            cellMenu.popup(tabItem, 0, -cellMenu.implicitHeight);
            // Its sections fit what is selected only once it is open: lift
            // it clear of the tabs at its full height.
            Qt.callLater(function() {
                var at = tabItem.mapToItem(cellMenu.parent, 0, 0);
                cellMenu.x = at.x;
                cellMenu.y = at.y - cellMenu.height - 4;
            });
        } else
            cellMenu.popup();
    }

    // Show the sheet of a tab with the whole of it selected, as it would be
    // to act on it from the grid: what the entries of its menu act on, but
    // for opening it in a window of its own.
    function goToSheet(index) {
        if (index < 0 || index >= tabs.length)
            return;
        viewSource(false);
        if (index !== tab)
            switchTab(index);
        if (!sheet.isConsts)
            selectAll();
    }

    // The cell a problem is in, from the problems list. A problem no cell
    // holds has nowhere to go.
    function goToProblem(item) {
        if (!item || item.sheet < 0 || item.sheet >= tabs.length)
            return;
        viewSource(false);
        if (item.sheet !== tab)
            switchTab(item.sheet);
        selectCell(item.row, item.col, false);
    }

    function keyMenu() {
        if (tabs.length === 0)
            return;
        if (selKind === "all" && !sheet.isConsts) {
            sheetMenu();
            return;
        }
        var x = gutterWidth - hflick.contentX;
        for (var c = 0; c < curCol; c++)
            x += colWidths[c];
        var y = headerHeight + topOf(posOf(curRow) + 1) - rowsView.contentY;
        cellMenu.popup(grid, Math.max(0, Math.min(grid.width - cellMenu.width, x)),
                       Math.max(headerHeight, Math.min(grid.height - rowHeight, y)));
    }

    function insertRow(below) {
        insertRows(below, 1);
    }

    // A new row after the last, wherever the selection is.
    function appendRow() {
        insertRows(true, 1, true);
    }

    function insertRows(below, count, atEnd) {
        if (sheet.isConsts || count < 1)
            return;
        var at = sheet.nrows === 0 ? 0 : (atEnd ? sheet.nrows : (below ? selBottom + 1 : selTop));
        // The left of the selection: a whole-row selection ends at the last
        // column, and following it would pan the view to the right.
        var col = selLeft;
        var whole = selKind === "row";
        keeping(at, 0, function() { file.insertRows(tab, at, count); });
        // Leave the new rows selected: as whole rows, if whole rows were.
        if (whole) {
            selectLine(true, at, false);
            selectLine(true, at + count - 1, true);
        } else {
            selectCell(at, col, false);
            selectCell(at + count - 1, col, true);
        }
        // Shown down to the last of them.
        showRow(at + count - 1);
    }

    // Rows go in above or below the selection: the ones cut or copied as
    // whole rows if any are waiting, else `count` blank ones.
    function insertRowsHere(below, count) {
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        if (rowsOnHand !== null)
            insertRowsOnHand(below);
        else
            insertRows(below, count);
    }

    // What to say when whole rows or columns pasted do not fit the sheet they
    // go into: rows wider than it are clipped, and columns longer than it
    // make it longer.
    function lengthNote(text, rows) {
        var lines = text.split("\n");
        if (rows)
            return lines[0].split("\t").length > sheet.columns.length
                ? "Source length is longer than target length, clipping cols." : "";
        return lines.length > sheet.nrows
            ? "Source length is longer than target length, adding rows." : "";
    }

    // Put the rows cut or copied as whole rows in above or below the
    // selection, where blank ones would go: cut rows move there, and copied
    // rows go in as copies, still on the clipboard to go in again.
    function insertRowsOnHand(below) {
        var hand = rowsOnHand;
        if (hand === null || sheet.isConsts)
            return;
        notice = "";
        var at = sheet.nrows === 0 ? 0 : (below ? selBottom + 1 : selTop);
        var count = hand.count;
        var whole = selKind === "row";
        var col = selLeft;
        var said = "";
        if (hand.elsewhere) {
            var from = foreign;
            grabbed = null;
            cutHold.grab = null;
            said = lengthNote(from.text, true);
            var m0 = file.undoMark();
            var bad = "";
            keeping(at, 0, function() {
                file.insertRows(tab, at, count);
                bad = file.pasteCells(tab, at, 0, at, 0, from.text);
                if (bad.length === 0)
                    file.deleteRows(from.tab, from.first, from.count);
            });
            file.joinSince(m0);
            if (bad.length > 0) {
                errorDialog.say(bad);
                return;
            }
        } else if (hand.cut) {
            var g = grabbed;
            grabbed = null;
            // Where they are already: nothing to move.
            if (at >= g.first && at <= g.first + g.count)
                return;
            // Once they are up, the rows above them have closed up.
            at = at < g.first ? at : at - g.count;
            notice = file.moveRows(tab, g.first, g.count, at);
            if (notice.length > 0)
                return;
        } else {
            // The rows and what goes in them are undone as one. They go
            // down from the first cell of the first new row, whole.
            var text = marked.text;
            said = lengthNote(text, true);
            var mark = file.undoMark();
            var problem = "";
            keeping(at, 0, function() {
                file.insertRows(tab, at, count);
                problem = file.pasteCells(tab, at, 0, at, 0, text);
            });
            file.joinSince(mark);
            if (problem.length > 0) {
                errorDialog.say(problem);
                return;
            }
        }
        // Leave them selected, as whole rows if whole rows were.
        if (whole) {
            selectLine(true, at, false);
            selectLine(true, at + count - 1, true);
        } else {
            selectCell(at, col, false);
            selectCell(at + count - 1, col, true);
        }
        showRow(at + count - 1);
        if (said.length > 0)
            notice = said;
    }

    // Columns go in before or after the selection: the ones cut or copied as
    // whole columns if any are waiting, else one new one, asked for by name.
    // The letters a spreadsheet gives column `n` (from 0): A to Z, then AA
    // to ZZ, which is as far as a sheet kept in letters goes.
    function columnLetters(n) {
        var a = String.fromCharCode(65 + n % 26);
        return n < 26 ? a : String.fromCharCode(65 + Math.floor(n / 26) - 1) + a;
    }
    readonly property int maxLetterColumns: 702
    // Whether the sheet's columns are named A, B, C... in order, as a new
    // sheet's are: more of them can then be added by number, carrying on
    // from the last.
    readonly property bool letterSheet: {
        var cols = sheet.columns;
        if (sheet.isConsts || cols.length === 0 || cols.length > maxLetterColumns)
            return false;
        for (var i = 0; i < cols.length; i++) {
            if (cols[i].name !== columnLetters(i))
                return false;
        }
        return true;
    }

    function insertColumnsHere(after) {
        if (disjoint) {
            notice = disjointNot;
            return;
        }
        var count = selRight - selLeft + 1;
        if (colsOnHand !== null)
            insertColumnsOnHand(after);
        else if (count > 1 && !sheet.isConsts && !frameSheet)
            insertBlankColumns(after ? selRight + 1 : selLeft, count);
        else
            promptDialog.ask("column", after ? selRight + 1 : selLeft);
    }

    // `count` blank columns at `at`, each named as the one to its left would
    // be offered, in one step to undo, and left selected.
    function insertBlankColumns(at, count) {
        var mark = file.undoMark();
        var problem = "";
        keeping(0, at, function() {
            for (var k = 0; k < count && problem.length === 0; k++)
                problem = file.insertColumn(tab, at + k, suggestedColumnName(at + k));
        });
        file.joinSince(mark);
        if (problem.length > 0)
            errorDialog.say(problem);
        selectLine(false, at, false);
        selectLine(false, at + count - 1, true);
    }

    // Put the columns cut or copied as whole columns in before or after the
    // selection: cut columns move there, and copied ones go in as copies,
    // named as those they came from, each made free with `_001`, `_002`...
    function insertColumnsOnHand(after) {
        var hand = colsOnHand;
        if (hand === null || sheet.isConsts)
            return;
        notice = "";
        var at = after ? selRight + 1 : selLeft;
        var count = hand.count;
        var said = "";
        if (hand.elsewhere) {
            var src = foreign;
            grabbed = null;
            cutHold.grab = null;
            said = lengthNote(src.text, false);
            var taken2 = namesTaken(-1, -1);
            var names2 = src.names.map(function(n) { return pastedName(n, src.tab, taken2); });
            var m0 = file.undoMark();
            var bad = "";
            var onlyFormulas = src.formulas !== undefined && src.formulas.every(function(f) { return f && f.length > 0; });
            if (frameSheet && !onlyFormulas)
                bad = "Only formula columns go into a file's sheet.";
            keeping(0, at, function() {
                if (bad.length > 0)
                    return;
                if (frameSheet) {
                    for (var j = 0; j < names2.length && bad.length === 0; j++)
                        bad = file.insertComputed(tab, at + j, names2[j], src.formulas[j]);
                } else {
                    for (var k = 0; k < names2.length && bad.length === 0; k++)
                        bad = file.insertColumn(tab, at + k, names2[k]);
                    if (bad.length === 0)
                        bad = file.pasteCells(tab, 0, at, 0, at, src.text);
                    if (bad.length === 0 && src.specs !== undefined)
                        applySpecs(src.specs, at, names2.length, false);
                }
                if (bad.length === 0)
                    bad = file.deleteColumns(src.tab, src.first, src.count);
            });
            file.joinSince(m0);
            if (bad.length > 0) {
                errorDialog.say(bad);
                return;
            }
        } else if (hand.cut) {
            var g = grabbed;
            grabbed = null;
            if (at >= g.first && at <= g.first + g.count)
                return;
            at = at < g.first ? at : at - g.count;
            notice = file.moveColumns(tab, g.first, g.count, at);
            if (notice.length > 0)
                return;
        } else {
            var m = marked;
            var from = tabs[m.tab].columns;
            var taken = namesTaken(-1, -1);
            var names = [];
            for (var i = 0; i < count; i++)
                names.push(copyName(from[markedCol(m, i)] ? from[markedCol(m, i)].name : "Column", taken));
            var text = m.text;
            said = lengthNote(text, false);
            var mark = file.undoMark();
            var problem = "";
            var formulas = [];
            for (var q = 0; q < count; q++) {
                var fc = from[markedCol(m, q)];
                formulas.push(fc && fc.computed ? fc.formula : "");
            }
            if (frameSheet && !formulas.every(function(f) { return f.length > 0; }))
                problem = "Only formula columns go into a file's sheet.";
            keeping(0, at, function() {
                if (problem.length > 0)
                    return;
                if (frameSheet) {
                    for (var j = 0; j < names.length && problem.length === 0; j++)
                        problem = file.insertComputed(tab, at + j, names[j], formulas[j]);
                    return;
                }
                for (var k = 0; k < names.length && problem.length === 0; k++)
                    problem = file.insertColumn(tab, at + k, names[k]);
                if (problem.length === 0)
                    problem = file.pasteCells(tab, 0, at, 0, at, text);
                if (problem.length === 0 && m.specs !== undefined)
                    applySpecs(m.specs, at, names.length, false);
            });
            file.joinSince(mark);
            if (problem.length > 0) {
                errorDialog.say(problem);
                return;
            }
        }
        selectLine(false, at, false);
        selectLine(false, at + count - 1, true);
        if (said.length > 0)
            notice = said;
    }

    function deleteRows() {
        if (sheet.isConsts || sheet.nrows === 0)
            return;
        // Rows picked one by one go from the last, in one step.
        if (disjoint && extraRows) {
            var runs = lineRanges, undo = file.undoMark();
            for (var k = runs.length - 1; k >= 0; k--) {
                var r = runs[k];
                keeping(r[0], 0, function() { file.deleteRows(tab, r[0], r[1] - r[0] + 1); });
            }
            file.joinSince(undo);
            selectLine(true, Math.min(runs[0][0], Math.max(0, sheet.nrows - 1)), false);
            hflick.contentX = 0;
            return;
        }
        var top = selTop, gone = selBottom - selTop + 1;
        var whole = selKind === "row";
        keeping(top, 0, function() { file.deleteRows(tab, top, gone); });
        // On the row that took their place: the whole of it, if whole rows
        // were deleted. Back to the first column, with the view panned
        // fully left.
        if (whole)
            selectLine(true, top, false);
        else
            selectCell(top, 0, false);
        hflick.contentX = 0;
    }

    // Right-click: keep a selection that contains the cell, otherwise move
    // to it. A negative row or column means the whole column or row.
    function openMenu(row, col) {
        commitEditing();
        grid.forceActiveFocus();
        var maxRow = Math.max(0, sheet.nrows - 1);
        var maxCol = Math.max(0, sheet.columns.length - 1);
        var inRows = row < 0 || (row >= selTop && row <= selBottom);
        var inCols = col < 0 || (col >= selLeft && col <= selRight);
        // A disjoint selection is kept where one of its lines is
        // right-clicked.
        if (disjoint && (extraRows ? col < 0 && inExtra(true, row) : row < 0 && inExtra(false, col)))
            inRows = inCols = true;
        if (!(inRows && inCols)) {
            extraLines = [];
            anchorRow = row < 0 ? maxRow : row;
            curRow = row < 0 ? 0 : row;
            anchorCol = col < 0 ? maxCol : col;
            curCol = col < 0 ? 0 : col;
            byRow = col < 0 && row >= 0;
            byCol = row < 0 && col >= 0;
        }
        cellMenu.popup();
    }

    // ---- files -------------------------------------------------------------

    function guard(action) {
        applySource();
        if (!file.modified) {
            run(action);
            return;
        }
        pendingAction = action;
        unsavedDialog.open();
    }

    function run(action) {
        if (action === "close") {
            closeConfirmed = true;
            close();
        } else if (action === "new") {
            file.newDocument();
            places = ({});
            tab = 0;
            switchTab(0);
        } else if (action === "open") {
            openDialog.show();
        } else if (action === "openUrl") {
            var url = pendingUrl;
            busy("Opening\u2026", function() {
                if (file.openUrl(url)) {
                    places = ({});
                    tab = 0;
                    switchTab(0);
                    // What an import changed or left behind.
                    if (file.notes.length > 0)
                        notesDialog.open();
                }
            });
        }
    }

    function save() {
        applySource();
        if (file.filePath.length === 0) {
            saveDialog.open();
            return false;
        }
        if (file.save())
            return true;
        // Another program got to the file first: what was to follow the save
        // waits for the answer.
        if (file.outside.length > 0)
            changedDialog.askSaving();
        else
            pendingAction = "";
        return false;
    }

    // Do what a save was asked for on the way to, if anything, once the file
    // is written; if it could not be, stay.
    function afterSave(saved) {
        var action = pendingAction;
        pendingAction = "";
        if (saved && action.length > 0)
            run(action);
    }

    onClosing: function(close) {
        applySource();
        // Nothing is lost while another window still shows the file.
        if (closeConfirmed || !file.modified || !alone) {
            dismissed();
            return;
        }
        close.accepted = false;
        guard("close");
    }

    Connections {
        target: file
        function onRevisionChanged() { win.reload(); }
        // The file in use is the one the next Open starts from.
        function onFilePathChanged() {
            if (file.filePath.length > 0)
                file.keepLastFile(file.filePath);
        }
    }

    Component.onCompleted: {
        wrapTimer.restart();
        plotTimer.restart();
        reportTimer.restart();
        reload();
        if (file.filePath.length > 0)
            file.keepLastFile(file.filePath);
        grid.forceActiveFocus();
    }

    // Follow a theme change made while the window was in the background.
    onActiveChanged: if (active) file.reloadTheme()

    // Development aid: OMASHEET_UI_SNAPSHOT=<file.png> saves a picture and quits.
    Timer {
        interval: 600
        running: file.snapshotPath.length > 0
        onTriggered: root.grabToImage(function(result) {
            result.saveToFile(file.snapshotPath);
            win.closeConfirmed = true;
            Qt.quit();
        })
    }

    // The clipboard, through a text control: QML has no clipboard object.
    TextEdit {
        id: clipboard
        visible: false
        textFormat: TextEdit.PlainText
        // What another program is given, for cells, is their values; a paste
        // here takes them back as they were written, formulas and all.
        function put(text) {
            clipboard.text = file.clipOut(text);
            clipboard.selectAll();
            clipboard.copy();
        }
        function take() {
            clipboard.text = "";
            clipboard.paste();
            return file.clipIn(clipboard.text);
        }
        // A sheet goes as its own text, to this file, another, or an editor.
        function putSheet(text) {
            clipboard.text = text;
            clipboard.selectAll();
            clipboard.copy();
        }
        function takeSheet() {
            clipboard.text = "";
            clipboard.paste();
            return clipboard.text;
        }
    }

    // ---- shortcuts ---------------------------------------------------------

    readonly property bool typing: editing || formulaField.activeFocus || barMessage.activeFocus || sourceText.activeFocus || promptDialog.opened
        || renamingTab >= 0

    // A File menu on Windows and macOS, where a menu bar is expected; the
    // keys are the shortcuts below, which the menu calls the same way.
    menuBar: Qt.platform.os === "osx" || Qt.platform.os === "windows" ? fileBar : null
    MenuBar {
        id: fileBar
        Menu {
            title: "File"
            Action { text: "New"; onTriggered: win.newFile() }
            Action { text: "Open…"; onTriggered: openDialog.show() }
            MenuSeparator {}
            Action { text: "Save"; onTriggered: win.save() }
            Action { text: "Save As…"; onTriggered: saveDialog.open() }
            Action { text: "Export…"; onTriggered: exportChoice.open() }
            MenuSeparator {}
            Action { text: "Close Window"; onTriggered: win.close() }
        }
    }

    Shortcut { sequence: "Ctrl+S"; onActivated: win.save() }
    Shortcut { sequence: "Ctrl+Shift+S"; onActivated: saveDialog.open() }
    Shortcut { sequence: "Ctrl+O"; onActivated: openDialog.show() }
    Shortcut { sequence: "Ctrl+E"; onActivated: exportChoice.open() }
    Shortcut { sequence: "Ctrl+Alt+N"; enabled: !win.typing; onActivated: win.newSheet(true) }
    Shortcut { sequence: "Ctrl+D"; enabled: !win.typing; onActivated: win.duplicateShownSheet() }
    Shortcut { sequence: "Ctrl+Alt+Shift+Left"; enabled: !win.typing; onActivated: win.moveShownSheet(-1) }
    Shortcut { sequence: "Ctrl+Alt+Shift+Right"; enabled: !win.typing; onActivated: win.moveShownSheet(1) }
    Shortcut { sequence: "Ctrl+K"; enabled: !win.typing; onActivated: promptDialog.ask("const") }
    Shortcut { sequence: "Ctrl+Shift+N"; onActivated: win.newWindow(win.tab) }
    Shortcut { sequence: "Ctrl+N"; onActivated: win.newFile() }
    // Cmd+W on a Mac (Qt reads Cmd as Ctrl there); the unsaved-changes check
    // in onClosing still applies.
    Shortcut { sequence: "Ctrl+W"; onActivated: win.close() }
    Shortcut { sequence: "Ctrl+Z"; enabled: !win.typing; onActivated: file.undo() }
    Shortcut { sequences: ["Ctrl+Shift+Z", "Ctrl+Y"]; enabled: !win.typing; onActivated: file.redo() }
    Shortcut { sequences: ["Ctrl++", "Ctrl+="]; onActivated: win.zoom(1) }
    Shortcut { sequence: "Ctrl+-"; onActivated: win.zoom(-1) }
    Shortcut { sequence: "Ctrl+0"; onActivated: win.zoom(0) }
    // With the arrows, or the brackets: not every keyboard has Page Up and
    // Page Down. Shift makes a brace of a bracket, and which of them a
    // keyboard reports, with Shift or without, is its own affair.
    Shortcut { sequences: ["Ctrl+Alt+Right", "Ctrl+Shift+]", "Ctrl+Shift+}", "Ctrl+}"]; onActivated: win.switchTab(win.tab + 1) }
    Shortcut { sequences: ["Ctrl+Alt+Left", "Ctrl+Shift+[", "Ctrl+Shift+{", "Ctrl+{"]; onActivated: win.switchTab(win.tab - 1) }
    Shortcut { sequence: "Ctrl+/"; onActivated: helpDialog.open() }
    Shortcut { sequence: "F1"; onActivated: functionsDialog.open() }
    Shortcut { sequence: "F2"; enabled: !win.showSource; onActivated: win.editInBox() }
    Shortcut { sequence: "F3"; onActivated: win.viewSource(!win.showSource) }
    // F5 is the column menu's Fix type, or Clear type where every column picked is declared.
    Shortcut {
        sequence: "F5"
        enabled: !win.editing && win.selKind === "column" && !win.sheet.isConsts && !win.disjoint
            && win.sheet.columns.length > 0
        onActivated: {
            var fixed = win.selCols().every(function(c) { return win.sheet.columns[c] && win.sheet.columns[c].declared; });
            if (fixed) win.setColumnTypes(""); else win.setColumnsGeneral();
        }
    }
    Shortcut { sequence: "F7"; onActivated: win.stepPlotAreas() }
    // F8 opens the notes with the keyboard in them, moves it there where they
    // are open already, and from inside them closes them.
    Shortcut { sequence: "F8"; enabled: !win.showSource; onActivated: win.stepNotes() }
    // F6 moves the keyboard to the style bar and back: arrows choose, Enter acts, Esc leaves.
    Shortcut {
        sequence: "F6"; enabled: !win.editing && win.canStyle
        onActivated: styleRow.at >= 0 ? styleRow.leave() : styleRow.enter(false)
    }
    Shortcut {
        sequence: "Shift+F6"; enabled: !win.editing && win.canStyle
        onActivated: styleRow.at >= 0 ? styleRow.leave() : styleRow.enter(true)
    }
    Shortcut { sequence: "F4"; enabled: !win.editing; onActivated: win.cycleMeta(1) }
    Shortcut { sequence: "Shift+F4"; enabled: !win.editing; onActivated: win.cycleMeta(-1) }
    Shortcut { sequences: ["Meta+F", "F11"]
        onActivated: win.visibility = win.visibility === Window.FullScreen ? Window.Windowed : Window.FullScreen }

    // ---- layout ------------------------------------------------------------

    Rectangle {
        id: root
        anchors.fill: parent
        color: win.pageColor
    }

    ColumnLayout {
        parent: root
        anchors.fill: parent
        spacing: 0

        // The entry box: the source of the current cell.
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: win.fontSize * 3 + 2
            color: win.panelColor
            // Above the grid, which comes next in the layout and would
            // otherwise be drawn over it: the formula box opens past this
            // bar's own height, and what is over the cells takes the
            // clicks there too.
            z: 2

            RowLayout {
                anchors.fill: parent
                anchors.leftMargin: 12
                anchors.rightMargin: 12
                spacing: 10

FooterButton { id: notesButton; label: "notes"; glyph: "note"; quiet: true; active: win.showNotes; lit: win.noteList.length + win.promptList.length > 0; tip: "Show the notes and prompt of the sheet (F8)"; onClicked: win.showNotes = !win.showNotes }

                TextEdit {
                    id: barRef
                    persistentSelection: true
                    PointHandler {
                        onPointChanged: if (active) win.pickAcross(barRef, point.scenePressPosition, point.scenePosition)
                    }
                    readonly property var column: win.hasCursor || win.oneFormula ? win.sheet.columns[win.curCol] : undefined
                    // The selection, as a formula would write it. Several
                    // columns go by position: a range is not written with
                    // names.
                    readonly property string across: win.selRight > win.selLeft
                        ? win.selLeft + ".." + win.selRight
                        : win.selLeft < win.sheet.columns.length ? win.sheet.columns[win.selLeft].name : ""
                    readonly property string down: win.selBottom > win.selTop
                        ? win.selTop + ".." + win.selBottom : "" + win.selTop
                    // `:=` marks a formula: the sheet's own where the sheet
                    // is calculated from one, the column's where the cursor
                    // is in a calculated column, and neither for a cell
                    // that holds what is written in it.
                    readonly property string mark: win.sheet.view || (column && column.computed) ? " :=" : ""
                    // What a click copies: the label without its mark, to
                    // paste into a formula.
                    readonly property string reference: win.sheet.isConsts
                        ? (column && win.curRow < win.sheet.nrows ? win.sheet.rows[win.curRow][0].d : "")
                        : win.sheet.view ? win.sheet.name
                        : across.length === 0 ? ""
                        : win.sheet.name + (win.selKind === "all" ? ""
                            : win.selKind === "row" ? "[; " + down + "]"
                            : win.selKind === "column" ? "[" + across + "]"
                            : "[" + across + "; " + down + "]")
                    text: reference + (win.sheet.isConsts ? "" : mark)
                    color: win.mutedColor
                    font: win.font
                    Layout.minimumWidth: 150
                    Layout.alignment: Qt.AlignVCenter
                    // Selectable, to copy part of it: a click with no drag
                    // copies the whole reference, and goes back to the cells.
                    readOnly: true
                    selectByMouse: true
                    selectionColor: win.accentColor
                    clip: true
                    onActiveFocusChanged: if (!activeFocus) win.dropPick()
                    Keys.onEscapePressed: grid.forceActiveFocus()
                    Keys.onPressed: function(event) { win.copyPicked(this, event); }
                    HoverHandler {
                        id: refHover
                        enabled: parent.reference.length > 0
                        cursorShape: Qt.PointingHandCursor
                        onHoveredChanged: win.hover(refHover, hovered ? "Click to copy " + parent.reference : "", false)
                    }
                    TapHandler {
                        enabled: parent.reference.length > 0
                        onTapped: {
                            if (parent.selectedText.length > 0)
                                return;
                            win.copyReference(parent.reference);
                            grid.forceActiveFocus();
                            // The pointer is still here, and its hint covers the status.
                            win.hover(refHover, file.status, false);
                        }
                    }
                }

                // The formula box. One line until the caret beside it is
                // pressed, then four with the rest scrolled, for a formula
                // written over several lines. A `TextArea` rather than a
                // `TextField` for that: Enter still commits, and Alt+Enter
                // is the newline, as a spreadsheet has it.
                // The caret that opens the box, kept to the left of it: the
                // box grows downwards and would cover one on the right.
                Text {
                    text: win.formulaOpen ? "\u2303" : "\u2304"
                    // Lit while the box is shut on a formula of several lines.
                    color: !win.formulaOpen && formulaField.source.indexOf("\n") >= 0
                        ? win.accentColor : win.mutedColor
                    font.family: win.font.family
                    font.pixelSize: win.fontSize
                    Layout.alignment: Qt.AlignVCenter
                    Layout.leftMargin: 2
                    MouseArea {
                        anchors.fill: parent
                        anchors.margins: -5
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            // Open, the box takes the keyboard, so its lines
                            // can be reached; closed, the grid has it back.
                            if (win.formulaOpen) {
                                win.formulaOpen = false;
                                grid.forceActiveFocus();
                            } else {
                                win.formulaOpen = true;
                                formulaField.forceActiveFocus();
                            }
                        }
                    }
                }

                // The slot the formula box sits in. It keeps the one line's
                // height whether the box is open or not, so nothing else in
                // the header moves; the box itself is drawn over the sheet
                // below, with a background to lift it off the cells and its
                // own clicks, the grid having none of it.
                Item {
                    id: formulaSlot
                    Layout.fillWidth: true
                    Layout.preferredHeight: Math.round(win.fontSize * 1.45) + 8
                    Layout.alignment: Qt.AlignVCenter

                    // The box is drawn here, a child of the window's root, laid
                    // over the slot and as tall as the box. Under the bar, which
                    // it opens past, Qt could take a click below the bar for one
                    // on the sheet, and close the box.
                    Item {
                        id: formulaFloat
                        parent: root
                        z: 60
                        // Where the slot is: each step up to the root.
                        function offset(side) {
                            var sum = 0;
                            for (var p = formulaSlot; p && p !== root; p = p.parent)
                                sum += p[side];
                            return sum;
                        }
                        x: offset("x")
                        y: offset("y")
                        width: formulaSlot.width
                        height: formulaScroll.height

                        Rectangle {
                            anchors.fill: formulaScroll
                            visible: win.formulaOpen
                            color: win.overColor
                            border.width: 1
                            border.color: win.lineColor
                            radius: 3
                        }

                        ScrollView {
                            id: formulaScroll
                            anchors.left: parent.left
                            // To the right edge in a narrow window; in a wide one
                            // a third of the window is left clear to its right,
                            // though never so much that it is under forty
                            // characters wide.
                            width: Math.min(parent.width, Math.max(win.fontSize * 40, parent.width - win.width / 3))
                            anchors.top: parent.top
                            height: win.formulaOpen
                                ? Math.round(win.fontSize * 4 * 1.45) + 12
                                : formulaSlot.height
                            clip: true
                            ScrollBar.horizontal.policy: ScrollBar.AlwaysOff
                            ScrollBar.vertical.policy: win.formulaOpen
                                ? ScrollBar.AsNeeded : ScrollBar.AlwaysOff

                            TextArea {
                                id: formulaField
                                persistentSelection: true
                                PointHandler {
                                    onPointChanged: if (active) win.pickAcross(formulaField, point.scenePressPosition, point.scenePosition)
                                }
                                font: win.font
                                color: win.textColor
                                selectByMouse: true
                                // The text sits down from the border, open or
                                // closed, so that it does not move when the box
                                // opens.
                                topPadding: 6
                                bottomPadding: 2
                                readonly property var cell: win.hasCursor || win.oneFormula ? win.cellAt(win.curRow, win.curCol) : null
                                // A calculated sheet has one formula, as a calculated
                                // column does: the box shows it whichever cell the
                                // cursor is in, and an edit is of the formula.
                                // A formula over several lines is shown with the
                                // four spaces the file joins its continuations
                                // by, whatever it was indented with: the box is
                                // where it is written, so the indent is kept
                                // here rather than read.
                                readonly property string source: win.sheet.view
                                    ? win.sheet.view.replace(/\n[ \t]*/g, "\n    ")
                                    : cell ? cell.s : ""
                                // Closed, the box is one line tall and holds the
                                // first line: the others would show as the top
                                // of a second line under it. The glyph on the
                                // right is what says there is more.
                                readonly property string shown: win.formulaOpen ? source : source.split("\n")[0]
                                readonly property bool locked: win.sheet.isConsts && win.curCol !== 1
                                readOnly: locked || (!cell && !win.sheet.view)
                                // Shown too while a cell is edited, where its cursor is there.
                                cursorVisible: activeFocus || win.editing
                                RefMarks { edit: formulaField }
                                placeholderText: cell || win.sheet.view || win.selKind !== "cells"
                                    ? "" : "No cell selected"
                                background: Item {}
                                // Closed, it is one line: the text runs on rather
                                // than wrapping, and the caret says there is more.
                                wrapMode: win.formulaOpen ? TextEdit.Wrap : TextEdit.NoWrap
                                onSourceChanged: if (!activeFocus) win.resetBox()
                                // It opens when it takes the keyboard holding
                                // more than one line, and closes when it loses
                                // it, so a click anywhere else closes it. A
                                // formula of one line is edited in the closed
                                // box. Open it holds every line, closed
                                // the first, and what is committed is what the
                                // box held while it had the keyboard, by Enter
                                // or by a click out of it.
                                onActiveFocusChanged: {
                                    if (activeFocus) {
                                        win.editor = formulaField;
                                        if (win.manyLines())
                                            win.formulaOpen = true;
                                        text = source;
                                        win.barEdit = {tab: win.tab, row: win.curRow,
                                            col: win.curCol, source: source};
                                    } else {
                                        win.dropPick();
                                        win.commitBar();
                                        if (win.editor === formulaField)
                                            win.editor = null;
                                        win.formulaOpen = false;
                                        win.resetBox();
                                    }
                                }
                                // Enter commits, whether the box is open or closed.
                                // Alt+Enter puts a newline in, which the file reads
                                // as a continuation of the line above.
                                Keys.onPressed: function(event) {
                                    win.copyPicked(formulaField, event);
                                    if (event.key !== Qt.Key_Return && event.key !== Qt.Key_Enter)
                                        return;
                                    event.accepted = true;
                                    if (event.modifiers & Qt.AltModifier) {
                                        // The four spaces a continuation line is
                                        // indented by go in with the newline, so
                                        // what is typed here is what the file
                                        // holds.
                                        formulaField.insert(formulaField.cursorPosition, "\n    ");
                                        if (!win.formulaOpen)
                                            win.formulaOpen = true;
                                        return;
                                    }
                                    if (!formulaField.readOnly)
                                        win.commit(formulaField.text, 0, 0);
                                    win.resetBox();
                                }
                                // The grid taking the keyboard back is what puts
                                // the box's text and its height back with it.
                                Keys.onEscapePressed: {
                                    win.barEdit = null;
                                    grid.forceActiveFocus();
                                }
                            }
                        }

                        // More formula than the one line shows.
                        Text {
                            visible: !win.formulaOpen && (formulaField.contentWidth > formulaField.width
                                || formulaField.source.indexOf("\n") >= 0)
                            anchors.right: parent.right
                            anchors.verticalCenter: parent.verticalCenter
                            z: 2
                            text: "\u2026"
                            color: win.mutedColor
                            font: win.font
                        }
                    }
                }

                // The style of the selection: bold, italic, heading level,
                // alignment. Whole columns and rows take all of them, a block
                // of cells takes an alignment, which is its columns'. The
                // \u22EF button folds all but undo, redo and the eyedropper away; in
                // a narrow window (see compactBar) they are in a box under it.
                Row {
                    id: styleRow
                    visible: win.canStyle
                    spacing: 2
                    Layout.alignment: Qt.AlignVCenter
                    Layout.rightMargin: 6
                    // F6 puts the keyboard here: the buttons that can be used,
                    // in order, and the one the keyboard is on, -1 where it is not.
                    property int at: -1
                    property int last: 0
                    function usable() {
                        var out = [];
                        function add(items) {
                            for (var i = 0; i < items.length; i++)
                                if (items[i] === restSlot && restSlot.visible)
                                    add(styleRest.children);
                                else if (items[i].visible && items[i].usable === true)
                                    out.push(items[i]);
                        }
                        add(children);
                        // In the box, they come after its button.
                        if (win.compactBar && styleMore.visible)
                            add(styleRest.children);
                        return out;
                    }
                    function ring(index) {
                        var all = usable();
                        var every = Array.from(children).concat(Array.from(styleRest.children));
                        for (var i = 0; i < every.length; i++)
                            if (every[i].usable !== undefined)
                                every[i].focused = false;
                        at = index;
                        if (index >= 0 && index < all.length) {
                            all[index].focused = true;
                            last = index;
                        }
                    }
                    // In from the grid, on the button last used (or the end, going back).
                    function enter(back) {
                        var all = usable();
                        if (all.length === 0)
                            return;
                        forceActiveFocus();
                        ring(back ? all.length - 1 : Math.min(last, all.length - 1));
                    }
                    function leave() {
                        ring(-1);
                        styleMore.close();
                        grid.forceActiveFocus();
                    }
                    onActiveFocusChanged: if (!activeFocus) ring(-1)
                    onVisibleChanged: if (!visible) styleMore.close()
                    Keys.onPressed: function(event) {
                        var all = usable();
                        if (all.length === 0 || at < 0) {
                            leave();
                            event.accepted = true;
                            return;
                        }
                        var k = event.key;
                        if (k === Qt.Key_Left)
                            ring(Math.max(0, at - 1));
                        else if (k === Qt.Key_Right)
                            ring(Math.min(all.length - 1, at + 1));
                        else if (k === Qt.Key_Home)
                            ring(0);
                        else if (k === Qt.Key_End)
                            ring(all.length - 1);
                        else if (k === Qt.Key_Return || k === Qt.Key_Enter || k === Qt.Key_Space
                                 || k === Qt.Key_Down)
                            all[at].pressed();
                        else if (k === Qt.Key_Escape)
                            leave();
                        else
                            return;
                        event.accepted = true;
                    }
                    StyleButton { label: "\u21B6"; tip: "Undo"; enabled: file.canUndo; onPressed: file.undo() }
                    StyleButton { label: "\u21B7"; tip: "Redo"; enabled: file.canRedo; onPressed: file.redo() }
                    Item { width: Math.round(win.fontSize * 0.6); height: 1 }
                    // On Omarchy: a color picked from the screen, and the
                    // theme in use loaded as a sheet or made anew from one.
                    StyleButton {
                        id: pickButton
                        visible: win.omarchy
                        label: "   \u25BE"
                        wide: true
                        active: win.colorPicking
                        onPressed: pickMenu.popup(pickButton, 0, pickButton.height)
                        // An eyedropper, drawn in the text's color.
                        Canvas {
                            id: dropper
                            readonly property color ink: win.textColor
                            onInkChanged: requestPaint()
                            width: Math.round(pickButton.height * 0.62)
                            height: width
                            x: 6
                            anchors.verticalCenter: parent.verticalCenter
                            onPaint: {
                                var g = getContext("2d"), n = width;
                                g.reset();
                                g.strokeStyle = ink;
                                g.fillStyle = ink;
                                g.lineCap = "round";
                                // The bulb, top right.
                                g.beginPath();
                                g.arc(n * 0.76, n * 0.24, n * 0.17, 0, 2 * Math.PI);
                                g.fill();
                                // The collar across the tube.
                                g.lineWidth = Math.max(1.5, n * 0.13);
                                g.beginPath();
                                g.moveTo(n * 0.46, n * 0.36);
                                g.lineTo(n * 0.64, n * 0.54);
                                g.stroke();
                                // The tube, down to the tip.
                                g.lineWidth = Math.max(1, n * 0.09);
                                g.beginPath();
                                g.moveTo(n * 0.58, n * 0.42);
                                g.lineTo(n * 0.16, n * 0.84);
                                g.stroke();
                                g.lineWidth = Math.max(1, n * 0.06);
                                g.beginPath();
                                g.moveTo(n * 0.16, n * 0.84);
                                g.lineTo(n * 0.06, n * 0.94);
                                g.stroke();
                            }
                        }
                    }
                    Menu {
                        topPadding: 2
                        bottomPadding: 2
                        id: pickMenu
                        width: Math.round(win.fontSize * 11)
                        onClosed: grid.forceActiveFocus()
                        StyleEntry { text: "Pick color"; enabled: win.canPickColor && !win.colorPicking; onTriggered: win.pickScreenColor() }
                        StyleEntry { text: "Load theme"; onTriggered: win.loadOmarchyTheme() }
                        StyleEntry { text: "Apply as theme\u2026"; onTriggered: win.askApplyTheme() }
                    }
                    // Where the style buttons stand in the bar, so that the
                    // button after them stays at the right.
                    Item {
                        id: restSlot
                        visible: !win.compactBar && !win.barFolded
                        width: styleRest.implicitWidth
                        height: styleRest.implicitHeight
                    }
                    Row {
                        id: styleRest
                        parent: win.compactBar ? styleHolder : restSlot
                        spacing: 2
                        // Moved from one to the other, it starts at its corner.
                        onParentChanged: { x = 0; y = 0 }
                        StyleButton { label: "B"; tip: "Bold"; bold: true; marking: true; active: (win.selStyle & 1) !== 0; onPressed: win.setStyle("bold", 0) }
                        StyleButton { label: "I"; tip: "Italic"; italic: true; marking: true; active: (win.selStyle & 2) !== 0; onPressed: win.setStyle("italic", 0) }
                        StyleButton {
                            id: levelButton
                            tip: "Head"
                            label: (((win.selStyle >> 2) & 7) > 0 ? "H" + ((win.selStyle >> 2) & 7) : "H") + " \u25BE"
                            wide: true
                            marking: true
                            active: ((win.selStyle >> 2) & 7) > 0
                            onPressed: levelMenu.popup(levelButton, 0, levelButton.height)
                        }
                        StyleButton { label: "\u03A3"; tip: "Sum"; marking: true; active: (win.selStyle & 32) !== 0; onPressed: win.setStyle("summary", 0) }
                        StyleButton {
                            id: alignButton
                            tip: "Align"
                            icon: true
                            label: (win.selAlign === "l" ? "\u2190" : win.selAlign === "c" ? "\u2194"
                                : win.selAlign === "r" ? "\u2192" : "\u2261") + " \u25BE"
                            wide: true
                            active: win.selAlign !== ""
                            onPressed: alignMenu.popup(alignButton, 0, alignButton.height)
                        }
                        StyleButton {
                            id: widthButton
                            tip: "Width"
                            icon: true
                            label: "\u21D4 \u25BE"
                            wide: true
                            active: win.selWidth > 0
                            onPressed: widthMenu.popup(widthButton, 0, widthButton.height)
                        }
                        StyleButton {
                            id: flowButton
                            tip: "Wrap"
                            icon: true
                            label: (win.selFlow === "clip" ? "\u21E5" : win.selFlow === "wrap" ? "\u21B5" : "\u21E2") + " \u25BE"
                            wide: true
                            enabled: win.selTextCols
                            active: win.selFlow !== ""
                            onPressed: flowMenu.popup(flowButton, 0, flowButton.height)
                        }
                        Item { width: Math.round(win.fontSize * 0.6); height: 1 }
                        StyleButton { label: "\u2744"; tip: "Freeze"; icon: true; active: win.frozen; onPressed: win.toggleFreeze() }
                        StyleButton {
                            id: viewButton
                            tip: "Hide"
                            icon: true
                            label: "\u2298 \u25BE"
                            wide: true
                            active: win.hiddenByReader > 0
                            onPressed: viewMenu.popup(viewButton, 0, viewButton.height)
                        }
                        StyleButton { label: "\u2715"; tip: "Clear"; icon: true; onPressed: clearStylesDialog.open() }
                    }
                    StyleButton {
                        id: styleMoreButton
                        label: "\u22EF"
                        active: styleMore.visible
                        onPressed: {
                            if (!win.compactBar) {
                                win.barFolded = !win.barFolded;
                            } else if (styleMore.visible) {
                                styleMore.close();
                            } else {
                                styleMore.open();
                                // From the keyboard, on to the first in the box.
                                if (styleRow.at >= 0)
                                    styleRow.ring(styleRow.at + 1);
                            }
                        }
                        Popup {
                            id: styleMore
                            x: styleMoreButton.width - width
                            y: styleMoreButton.height + 4
                            padding: 6
                            // Held inside the window, however narrow.
                            margins: 4
                            // The keyboard stays with the bar, which steps
                            // through what is in here.
                            focus: false
                            closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutsideParent
                            contentItem: Item {
                                id: styleHolder
                                implicitWidth: styleRest.implicitWidth
                                implicitHeight: styleRest.implicitHeight
                            }
                        }
                    }
                    Menu {
                        topPadding: 2
                        bottomPadding: 2
                        id: viewMenu
                        width: Math.round(win.fontSize * 10)
                        onClosed: grid.forceActiveFocus()
                        StyleEntry { text: "\u2298 Hide " + (win.selKind === "row" ? "row" : "col"); onTriggered: win.hideSelected() }
                        StyleEntry { text: "Hide empty"; onTriggered: win.hideEmpty() }
                        StyleEntry { text: "Show last"; enabled: win.canShowLast; onTriggered: win.showLast() }
                        StyleEntry { text: "Show all" + (win.hiddenByReader > 0 ? " (" + win.hiddenByReader + ")" : ""); enabled: win.canShowLast; onTriggered: win.showAllHidden() }
                        StyleEntry { text: "Hide again"; enabled: win.canHideAgain; onTriggered: win.hideAgain() }
                    }
                    Menu {
                        topPadding: 2
                        bottomPadding: 2
                        id: flowMenu
                        width: Math.round(win.fontSize * 3.5)
                        onClosed: grid.forceActiveFocus()
                        StyleEntry { text: "\u21E2"; current: win.selFlow === ""; onTriggered: win.setFlow("") }
                        StyleEntry { text: "\u21E5"; current: win.selFlow === "clip"; onTriggered: win.setFlow("clip") }
                        StyleEntry { text: "\u21B5"; current: win.selFlow === "wrap"; onTriggered: win.setFlow("wrap") }
                    }
                    Menu {
                        topPadding: 2
                        bottomPadding: 2
                        id: widthMenu
                        width: Math.round(win.fontSize * 4)
                        onClosed: grid.forceActiveFocus()
                        StyleEntry { text: "auto"; current: win.selWidth === 0; onTriggered: win.setWidth(0) }
                        Repeater {
                            model: win.widthChoices
                            delegate: StyleEntry {
                                required property int modelData
                                text: modelData
                                current: win.selWidth === modelData
                                onTriggered: win.setWidth(modelData)
                            }
                        }
                        StyleEntry {
                            id: fullWidthEntry
                            // Worked out each time the list opens: the window
                            // may have changed size since.
                            property int chars: 0
                            text: "full"
                            current: chars > 0 && win.selWidth === chars
                            onTriggered: win.setWidth(win.fullWidthChars())
                            Connections {
                                target: widthMenu
                                function onAboutToShow() { fullWidthEntry.chars = win.fullWidthChars() }
                            }
                        }
                    }
                    Menu {
                        topPadding: 2
                        bottomPadding: 2
                        id: alignMenu
                        width: Math.round(win.fontSize * 3.5)
                        onClosed: grid.forceActiveFocus()
                        StyleEntry { glyph: true; text: "\u2261"; current: win.selAlign === ""; onTriggered: win.setStyle("align", "") }
                        StyleEntry { glyph: true; text: "\u2190"; current: win.selAlign === "l"; onTriggered: win.setStyle("align", "l") }
                        StyleEntry { glyph: true; text: "\u2194"; current: win.selAlign === "c"; onTriggered: win.setStyle("align", "c") }
                        StyleEntry { glyph: true; text: "\u2192"; current: win.selAlign === "r"; onTriggered: win.setStyle("align", "r") }
                    }
                    Menu {
                        topPadding: 2
                        bottomPadding: 2
                        id: levelMenu
                        width: Math.round(win.fontSize * 3.5)
                        onClosed: grid.forceActiveFocus()
                        StyleEntry { text: "\u2205"; current: ((win.selStyle >> 2) & 7) === 0; onTriggered: win.setStyle("level", (win.selStyle >> 2) & 7) }
                        StyleEntry { text: "H1"; current: ((win.selStyle >> 2) & 7) === 1; onTriggered: win.setStyle("level", 1) }
                        StyleEntry { text: "H2"; current: ((win.selStyle >> 2) & 7) === 2; onTriggered: win.setStyle("level", 2) }
                        StyleEntry { text: "H3"; current: ((win.selStyle >> 2) & 7) === 3; onTriggered: win.setStyle("level", 3) }
                        StyleEntry { text: "H4"; current: ((win.selStyle >> 2) & 7) === 4; onTriggered: win.setStyle("level", 4) }
                        StyleEntry { text: "H5"; current: ((win.selStyle >> 2) & 7) === 5; onTriggered: win.setStyle("level", 5) }
                        StyleEntry { text: "H6"; current: ((win.selStyle >> 2) & 7) === 6; onTriggered: win.setStyle("level", 6) }
                    }
                }
            }

            Rectangle {
                anchors.bottom: parent.bottom
                width: parent.width
                height: 1
                color: win.lineColor
            }
        }

        // The grid.
        FocusScope {
            id: grid
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: !win.showSource
            // The plot pane or the preview takes the right of it.
            Layout.rightMargin: win.reportWidth + (win.showPlot ? win.plotTotalWidth : win.showPreview ? win.previewWidth : 0)
            // The notes take the left of it, or the top.
            Layout.leftMargin: win.showNotes && !win.showSource && !win.notesBelow && !win.notesAbove ? win.notesWidth : 0
            Layout.bottomMargin: win.notesInset
            Layout.topMargin: win.notesTopInset
            focus: true

            Keys.onPressed: function(event) {
                if (win.editing)
                    return;
                var ctrl = event.modifiers & Qt.ControlModifier;
                var shift = event.modifiers & Qt.ShiftModifier;
                var page = Math.max(1, Math.floor(rowsView.height / win.rowHeight) - 1);
                event.accepted = true;
                switch (event.key) {
                case Qt.Key_Up: win.arrow(-1, 0, ctrl, shift); break;
                case Qt.Key_Down: win.arrow(1, 0, ctrl, shift); break;
                case Qt.Key_Left: win.arrow(0, -1, ctrl, shift); break;
                case Qt.Key_Right: win.arrow(0, 1, ctrl, shift); break;
                case Qt.Key_PageUp: win.selectCell(win.rowAt(Math.max(0, win.posOf(win.curRow) - page)), win.curCol, shift); break;
                case Qt.Key_PageDown: win.selectCell(win.rowAt(Math.min(win.shownCount - 1, win.posOf(win.curRow) + page)), win.curCol, shift); break;
                case Qt.Key_Home: win.selectCell(ctrl ? 0 : win.curRow, 0, shift); break;
                case Qt.Key_End: win.selectCell(ctrl ? win.sheet.nrows - 1 : win.curRow, win.sheet.columns.length - 1, shift); break;
                case Qt.Key_Tab: win.selectCell(win.curRow, win.curCol + 1, false); break;
                case Qt.Key_Backtab: win.selectCell(win.curRow, win.curCol - 1, false); break;
                // F2 edits the cell in place, as Enter does a single cell.
                case Qt.Key_F2:
                    if (win.selKind === "cells" && win.selTop === win.selBottom && win.selLeft === win.selRight)
                        win.startEditing(null);
                    break;
                case Qt.Key_Return:
                case Qt.Key_Enter:
                    // A row goes in beside whole rows, or one cell, and a
                    // column beside whole columns, and nothing else.
                    if (ctrl) {
                        if (win.selKind === "row")
                            win.insertRowsHere(!shift, win.selBottom - win.selTop + 1);
                        else if (win.selKind === "column")
                            win.insertColumnsHere(!shift);
                        else if (win.selKind === "cells" && win.selTop === win.selBottom && win.selLeft === win.selRight)
                            win.insertRowsHere(!shift, 1);
                    }
                    // Only a single cell is edited in place: a block, rows,
                    // columns or the sheet are left as they are.
                    else if (win.selKind === "cells" && win.selTop === win.selBottom && win.selLeft === win.selRight)
                        win.startEditing(null);
                    break;
                case Qt.Key_Delete:
                    if (ctrl) {
                        // The whole of what is selected goes: a sheet, its
                        // columns or its rows. Cells are only cleared.
                        if (win.selKind === "all") win.deleteSheet();
                        else if (win.selKind === "column") win.deleteColumns();
                        else if (win.selKind === "row") win.deleteRows();
                    } else {
                        win.clearSelection();
                    }
                    break;
                case Qt.Key_Backspace: win.clearSelection(); break;
                case Qt.Key_Escape:
                    if (styleMore.visible) {
                        styleMore.close();
                        break;
                    }
                    // Rows, columns or the sheet copied or cut: Esc lets go of
                    // them, and leaves them selected for another Esc.
                    if (win.outline !== null && ((win.outline.columns && win.selKind === "column")
                                                 || (win.outline.rows && win.selKind === "row")
                                                 || (win.sheetMark !== null && win.selKind === "all")))
                        win.unmark();
                    else
                        win.deselect();
                    break;
                case Qt.Key_Menu: win.keyMenu(); break;
                default:
                    if (ctrl && (event.key === Qt.Key_BraceRight || (shift && event.key === Qt.Key_BracketRight))) {
                        // The brackets again, should the shortcut not see them.
                        win.switchTab(win.tab + 1);
                    } else if (ctrl && (event.key === Qt.Key_BraceLeft || (shift && event.key === Qt.Key_BracketLeft))) {
                        win.switchTab(win.tab - 1);
                    } else if (ctrl && event.key === Qt.Key_Period) {
                        win.keyMenu();
                    } else if (ctrl && !(event.modifiers & Qt.AltModifier) && !shift && event.key === Qt.Key_B) {
                        win.setStyle("bold", 0);
                    } else if (ctrl && !(event.modifiers & Qt.AltModifier) && !shift && event.key === Qt.Key_I) {
                        win.setStyle("italic", 0);
                    } else if (ctrl && (event.modifiers & Qt.AltModifier) && event.key >= Qt.Key_1 && event.key <= Qt.Key_6) {
                        win.setStyle("level", event.key - Qt.Key_0);
                    } else if (ctrl && (event.modifiers & Qt.AltModifier) && event.key === Qt.Key_L) {
                        win.setStyle("align", "l");
                    } else if (ctrl && (event.modifiers & Qt.AltModifier) && event.key === Qt.Key_E) {
                        win.setStyle("align", "c");
                    } else if (ctrl && (event.modifiers & Qt.AltModifier) && event.key === Qt.Key_R) {
                        win.setStyle("align", "r");
                    } else if (ctrl && event.key === Qt.Key_C) {
                        win.copySelection();
                    } else if (ctrl && event.key === Qt.Key_X) {
                        win.cutSelection();
                    } else if (ctrl && shift && event.key === Qt.Key_T) {
                        if (win.canTranspose) win.pasteTransposed();
                    } else if (ctrl && shift && event.key === Qt.Key_F) {
                        if (win.canPasteFormat) win.pasteFormat();
                    } else if (ctrl && shift && event.key === Qt.Key_R) {
                        if (win.canPasteReference) win.pasteReference();
                    } else if (ctrl && event.key === Qt.Key_V) {
                        if (shift) {
                            if (!win.marked || !win.spansFormula(win.marked)) win.pasteValues();
                        }
                        else
                            win.pasteSelection();
                    } else if (ctrl && event.key === Qt.Key_A) {
                        win.selectAll();
                    } else if (!ctrl && !(event.modifiers & (Qt.AltModifier | Qt.MetaModifier))
                               && event.text.length === 1 && event.text.charCodeAt(0) >= 32
                               && event.text.charCodeAt(0) !== 127) {
                        // Typing replaces the cell.
                        win.startEditing(event.text);
                    } else {
                        event.accepted = false;
                    }
                }
            }

            Text {
                anchors.centerIn: parent
                visible: win.tabs.length === 0
                text: "This file has no sheets yet.\nUse + Sheet below to add one."
                horizontalAlignment: Text.AlignHCenter
                color: win.mutedColor
                font: win.font
            }

            Flickable {
                id: hflick
                anchors.fill: parent
                anchors.rightMargin: vbar.width
                anchors.bottomMargin: hbar.needed ? hbar.height : 0
                // With columns frozen it scrolls on until the last column
                // is against them.
                contentWidth: Math.max(win.gutterWidth + win.totalWidth + win.editSpill,
                    win.colStops.length > 0 ? win.colStops[win.colStops.length - 1] + width : 0)
                onContentXChanged: Qt.callLater(win.snapX)
                onMovementEnded: win.snapX()
                contentHeight: height
                flickableDirection: Flickable.HorizontalFlick
                boundsBehavior: Flickable.StopAtBounds
                clip: true
                visible: win.tabs.length > 0
                ScrollBar.horizontal: hbar

                // The edges of the frozen panes, over everything: a line under the
                // frozen rows and one beside the frozen columns, which stay where
                // they are as the rest scrolls.
                Rectangle {
                    parent: hflick.contentItem
                    visible: win.frozenRows > 0
                    x: hflick.contentX
                    y: win.headerHeight + win.topOf(win.frozenRows) - 1
                    width: hflick.width
                    height: 2
                    color: win.blockLineColor
                    z: 7
                }
                Rectangle {
                    parent: hflick.contentItem
                    visible: win.frozenCols > 0
                    x: hflick.contentX + win.frozenEdge - 1
                    y: 0
                    width: 2
                    height: hflick.height
                    color: win.blockLineColor
                    z: 7
                }
                // Where a dragged column would land.
                Rectangle {
                    parent: hflick.contentItem
                    visible: win.colDrag !== null
                    x: win.colDrag ? win.gapX(win.colDrag.gap) - 1 : 0
                    y: 0
                    width: 2
                    height: win.headerHeight
                    color: win.accentColor
                    z: 5
                }
                Column {
                    // Column headers: name over type.
                    Row {
                        id: headRow
                        height: win.headerHeight
                        // The corner: the whole sheet.
                        Rectangle {
                            z: 5
                            transform: Translate { x: win.frozenCols > 0 ? hflick.contentX : 0 }
                            width: win.gutterWidth
                            height: win.headerHeight
                            color: win.pinnedFill(win.frozenCols > 0, win.selKind === "all"
                                ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.16)
                                : win.panelColor)
                            // The whole sheet copied or cut is outlined round its margins.
                            readonly property bool marked: win.outline !== null && win.outline.rows && win.outline.columns
                            MarkEdge { visible: parent.marked; width: parent.width; height: 1 }
                            MarkEdge { visible: parent.marked; width: 1; height: parent.height }
                            // Show the blocks down to a depth: 0 is every block closed,
                            // and the last of the numbers is every block open. The
                            // columns' are on the top line, pointing right as their
                            // carets do, and the rows' under them, pointing down.
                            Column {
                                visible: win.hasBlocks
                                z: 3
                                anchors.right: parent.right
                                anchors.rightMargin: 3 + win.numberWidth
                                anchors.bottom: parent.bottom
                                anchors.bottomMargin: 3
                                spacing: 1
                                Repeater {
                                    model: [
                                        { kind: "cols", count: win.colLevelCount, dir: 90 },
                                        { kind: "rows", count: win.rowLevelCount, dir: 180 }
                                    ]
                                    Row {
                                        id: levelRow
                                        required property var modelData
                                        visible: modelData.count > 0
                                        // Flush right, so the buttons stand where the carets expect.
                                        x: parent.width - width
                                        spacing: 1
                                        Chevron {
                                            anchors.verticalCenter: parent.verticalCenter
                                            dir: levelRow.modelData.dir
                                        }
                                        Repeater {
                                            model: levelRow.modelData.count
                                            Rectangle {
                                                required property int index
                                                width: win.levelButtonWidth
                                                height: Math.round(win.fontSize * 0.95)
                                                radius: 2
                                                color: levelArea.containsMouse ? win.lineColor : "transparent"
                                                border.color: win.lineColor
                                                Text {
                                                    anchors.centerIn: parent
                                                    text: parent.index
                                                    color: win.mutedColor
                                                    font.pixelSize: win.captionSize
                                                }
                                                MouseArea {
                                                    id: levelArea
                                                    anchors.fill: parent
                                                    hoverEnabled: true
                                                    cursorShape: Qt.PointingHandCursor
                                                    onClicked: win.showLevel(levelRow.modelData.kind, parent.index + 1)
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                            MouseArea {
                                anchors.fill: parent
                                enabled: !win.sheet.isConsts
                                acceptedButtons: Qt.LeftButton | Qt.RightButton
                                // A right-click opens the sheet's menu, above its tab.
                                onClicked: function(mouse) {
                                    win.commitEditing();
                                    win.selectAll();
                                    if (mouse.button === Qt.RightButton) {
                                        grid.forceActiveFocus();
                                        win.sheetMenu();
                                    }
                                }
                            }
                        }
                        Repeater {
                            id: headCells
                            model: win.sheet.columns.length
                            Rectangle {
                                id: headCell
                                required property int index
                                z: index < win.frozenCols ? 4 : 0
                                transform: Translate { x: headCell.index < win.frozenCols ? hflick.contentX : 0 }
                                readonly property var column: win.sheet.columns[index]
                                NoteTip { text: headCell.column ? win.noteMap["c:" + headCell.column.name] || "" : "" }
                                // The name is being typed over, in place.
                                property bool renaming: false
                                Connections {
                                    target: win
                                    function onRenameColumnAsked(col) {
                                        if (col === headCell.index && !win.refusedRename(col))
                                            headCell.renaming = true;
                                    }
                                }
                                width: win.colWidths[index] || 0
                                visible: width > 0
                                height: win.headerHeight
                                // Stronger while the sort and filter box beside it is open.
                                color: win.pinnedFill(index < win.frozenCols, (columnPopup.visible && columnPopup.col === index)
                                    || ((typePopup.visible || unitPopup.visible || formatPopup.visible)
                                        && index >= win.selLeft && index <= win.selRight)
                                    ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.4)
                                    : (index >= win.selLeft && index <= win.selRight) || win.inExtra(false, index)
                                    ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.16)
                                    : win.plotDrawn[index] ? win.plottedHeadTint
                                    : win.panelColor)
                                // Shown in the plot beside the sheet.
                                Rectangle {
                                    visible: !!win.plotDrawn[headCell.index]
                                    width: parent.width
                                    height: 3
                                    color: win.accentColor
                                }
                                Column {
                                    id: headLabels
                                    anchors.verticalCenter: parent.verticalCenter
                                    x: 7 + win.colCaretShift(headCell.index)
                                    width: parent.width - 14 - win.colCaretShift(headCell.index)
                                    Text {
                                        id: nameLine
                                        // Clear of the telltale, which stands to its right.
                                        width: parent.width - filterButton.width
                                        text: headCell.column ? (headCell.index === 0 && win.treeKeys > 0 ? win.treeTitle : headCell.column.name) : ""
                                        color: win.textColor
                                        font.family: win.font.family
                                        font.features: win.font.features
                                        font.pixelSize: win.fontSize * win.levelScale(headCell.column ? (headCell.column.style >> 2) & 7 : 0)
                                        font.bold: true
                                        font.italic: !!headCell.column && (headCell.column.style & 2) !== 0
                                        horizontalAlignment: win.alignment(headCell.column ? headCell.column.align : "", false)
                                        elide: Text.ElideRight
                                    }
                                    // The type, always muted, with a mark right before it in
                                    // the accent color: `:` where the type is set, `=` in a
                                    // formula column, and `:=` where it is both. `[]` follows
                                    // it where it has a format, which the context menu shows
                                    // and changes.
                                    Text {
                                        id: typeLine
                                        visible: !win.slimCols[headCell.index]
                                        readonly property bool computed: !!headCell.column && headCell.column.computed && !win.sheet.isConsts
                                        readonly property bool declared: !!headCell.column && headCell.column.declared
                                        readonly property string mark: (computed ? "=" : "") + (declared ? ":" : "")
                                        readonly property bool formatted: !!headCell.column && !!headCell.column.format
                                        width: parent.width
                                        textFormat: Text.StyledText
                                        text: !headCell.column ? ""
                                            : (mark.length > 0 ? "<font color=\"" + win.accentColor + "\">" + mark + "</font>" : "")
                                              + win.typeLabel(headCell.column)
                                        color: win.mutedColor
                                        font.family: win.font.family
                                        font.features: win.font.features
                                        font.pixelSize: win.typeSize
                                        // Cut at the column's edge where a width set for it is
                                        // narrower than its type: it must not run into the next head.
                                        elide: Text.ElideRight
                                    }
                                }
                                // The caret of a block of columns headed here.
                                Chevron {
                                    readonly property var block: win.colHeads[headCell.index]
                                    visible: !!block
                                    z: 3
                                    x: 2 + win.colDepth(headCell.index) * win.caretStep
                                    y: headLabels.y + nameLine.height / 2 - height / 2
                                    dir: win.isFolded("cols", headCell.index) ? 180 : 90
                                    MouseArea {
                                        anchors.fill: parent
                                        anchors.margins: -3
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: function(mouse) {
                                            win.toggleFold("cols", headCell.index, (mouse.modifiers & Qt.AltModifier) !== 0);
                                        }
                                    }
                                }
                                // The telltale to the right of the name and a little
                                // below its middle, which opens the column's sort and
                                // filter, with room for a caret above or below it: an
                                // empty circle unless
                                // the column is filtered, when it is solid; a sort
                                // is shown by the caret alone, an up caret above the
                                // circle once sorted ascending and a down caret
                                // below it once sorted descending.
                                Item {
                                    id: filterButton
                                    // Above the header's own mouse area, which
                                    // comes after it and covers the whole cell.
                                    z: 2
                                    visible: !win.sheet.isConsts
                                    opacity: win.hasBlocks ? 0.3 : 1
                                    readonly property bool active: win.filtered(headCell.index)
                                    readonly property string sorted: win.sortedAs(headCell.index)
                                    readonly property bool solid: active
                                    width: visible ? win.noteSize : 0
                                    height: win.noteSize + 2
                                    anchors.right: parent.right
                                    anchors.rightMargin: 4
                                    y: headLabels.y + nameLine.height / 2 + 3 - height / 2
                                    Text {
                                        id: dot
                                        anchors.centerIn: parent
                                        text: filterButton.solid ? "\u25CF" : "\u25CB"
                                        color: filterButton.solid ? win.accentColor : win.mutedColor
                                        font.pixelSize: win.noteSize
                                    }
                                    // The sort's caret: one chevron, drawn here rather than
                                    // set in a font, whose up and down carets differ in
                                    // weight and in where they sit. Descending is the same
                                    // chevron turned over, and it stands as far below the
                                    // circle's middle as the ascending one stands above it,
                                    // so the two are mirror images.
                                    Item {
                                        id: caret
                                        visible: filterButton.sorted.length > 0
                                        readonly property real span: Math.round(win.noteSize * 0.95)
                                        readonly property real arm: span / 2 / Math.cos(40 * Math.PI / 180)
                                        readonly property real thick: Math.max(2, Math.round(win.noteSize / 6))
                                        width: span
                                        height: Math.ceil(arm * Math.sin(40 * Math.PI / 180) + thick)
                                        x: dot.x + (dot.width - width) / 2
                                        y: dot.y + dot.height / 2 - height / 2
                                            + (filterButton.sorted === "asc" ? -1 : 1) * (win.noteSize * 0.5 + height / 2 - 1)
                                        rotation: filterButton.sorted === "asc" ? 0 : 180
                                        Rectangle {
                                            x: caret.span / 2 - caret.arm
                                            y: 0
                                            width: caret.arm
                                            height: caret.thick
                                            radius: caret.thick / 2
                                            color: win.accentColor
                                            transformOrigin: Item.Right
                                            rotation: -40
                                        }
                                        Rectangle {
                                            x: caret.span / 2
                                            y: 0
                                            width: caret.arm
                                            height: caret.thick
                                            radius: caret.thick / 2
                                            color: win.accentColor
                                            transformOrigin: Item.Left
                                            rotation: 40
                                        }
                                    }
                                    MouseArea {
                                        anchors.fill: parent
                                        anchors.margins: -4
                                        hoverEnabled: true
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: columnPopup.openFor(headCell.index, headCell)
                                    }
                                }
                                Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: win.lineColor }
                                ColBox { col: index }
                                Rectangle { visible: !!win.colSeams[index]; anchors.right: parent.right; anchors.rightMargin: 3; width: 1; height: parent.height; color: win.blockLineColor }
                                Rectangle { visible: !!win.colSeams.lead && index === win.firstCol; anchors.left: parent.left; width: 1; height: parent.height; color: win.blockLineColor }
                                Rectangle { visible: !!win.colSeams.lead && index === win.firstCol; anchors.left: parent.left; anchors.leftMargin: 3; width: 1; height: parent.height; color: win.blockLineColor }
                                Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: win.lineColor }
                                // Columns copied or cut are marked from their headers down.
                                readonly property bool marked: win.outline !== null && win.outline.columns
                                    && win.outlineHas(false, index)
                                MarkEdge { visible: headCell.marked; width: parent.width; height: 1 }
                                MarkEdge { visible: headCell.marked && win.outlineStarts(false, headCell.index) && !win.outline.rows; width: 1; height: parent.height }
                                MarkEdge { visible: headCell.marked && win.outlineEnds(false, headCell.index); anchors.right: parent.right; width: 1; height: parent.height }
                                HoverHandler {
                                    onHoveredChanged: {
                                        if (hovered)
                                            win.hoverCol = headCell.index;
                                        else if (win.hoverCol === headCell.index)
                                            win.hoverCol = -1;
                                    }
                                }
                                MouseArea {
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    // A press on a header that is already selected takes the
                                    // selected columns up to be moved, if it goes on to a
                                    // drag; a click on it selects that column alone, as
                                    // anywhere else. A press elsewhere selects, and a drag
                                    // from it selects along the headers.
                                    property bool moving: false
                                    property real pressX: 0
                                    function selectHere(mouse) {
                                        // Select the whole column.
                                        win.commitEditing();
                                        var was = mouse.button === Qt.LeftButton ? win.closeMeta() : [];
                                        if (!(mouse.modifiers & Qt.ShiftModifier))
                                            win.extraLines = [];
                                        win.byRow = false;
                                        win.byCol = true;
                                        // The cursor waits in the first cell.
                                        win.anchorRow = Math.max(0, win.sheet.nrows - 1);
                                        win.anchorCol = (mouse.modifiers & Qt.ShiftModifier) ? win.anchorCol : headCell.index;
                                        win.curRow = 0;
                                        win.curCol = headCell.index;
                                        win.reopenMeta(was);
                                    }
                                    onPressed: function(mouse) {
                                        if (mouse.button === Qt.RightButton) {
                                            win.openMenu(-1, headCell.index);
                                            return;
                                        }
                                        pressX = mouse.x;
                                        // ⌘-click picks columns one by one.
                                        if ((mouse.modifiers & Qt.ControlModifier) && !win.sheet.isConsts) {
                                            moving = false;
                                            var was = win.closeMeta();
                                            win.addLine(false, headCell.index, (mouse.modifiers & Qt.ShiftModifier) !== 0);
                                            win.reopenMeta(was);
                                            return;
                                        }
                                        moving = win.selKind === "column" && !(mouse.modifiers & Qt.ShiftModifier) && !win.disjoint
                                            && headCell.index >= win.selLeft && headCell.index <= win.selRight
                                            && !win.sheet.isConsts && win.sheet.columns.length > 1;
                                        if (!moving)
                                            selectHere(mouse);
                                    }
                                    onReleased: function(mouse) {
                                        if (win.colDrag)
                                            win.dropColumns();
                                        else if (moving)
                                            selectHere(mouse);
                                        moving = false;
                                    }
                                    onCanceled: {
                                        win.colDrag = null;
                                        moving = false;
                                    }
                                    preventStealing: true
                                    // Drag along the headers for several columns, or move
                                    // the selected ones.
                                    onPositionChanged: function(mouse) {
                                        if (!(pressedButtons & Qt.LeftButton))
                                            return;
                                        if (moving) {
                                            if (!win.colDrag) {
                                                if (Math.abs(mouse.x - pressX) < 5)
                                                    return;
                                                win.beginColumnDrag(headCell.index);
                                            }
                                            win.hoverColumnDrag(mapToItem(headRow, mouse.x, 0).x);
                                            return;
                                        }
                                        var x = mapToItem(rowsView, mouse.x, mouse.y).x - win.gutterWidth;
                                        var c = 0;
                                        while (c < win.colWidths.length - 1 && x > win.colWidths[c]) {
                                            x -= win.colWidths[c];
                                            c++;
                                        }
                                        win.selectLine(false, c, true);
                                    }
                                    // On the type, fix or clear it, as the
                                    // menu does; above it, rename the column where
                                    // its name is.
                                    onDoubleClicked: function(mouse) {
                                        if (mouse.button !== Qt.LeftButton || win.sheet.isConsts || !headCell.column)
                                            return;
                                        win.notice = "";
                                        if (typeLine.visible && mouse.y >= headLabels.y + typeLine.y) {
                                            win.toggleDeclared(headCell.index);
                                            return;
                                        }
                                        if (!win.refusedRename(headCell.index))
                                            headCell.renaming = true;
                                    }
                                }
                                // The edges of the header, grabbed to set the width of
                                // the column to the left of the line; a double-click
                                // goes back to `auto`.
                                Repeater {
                                    model: 2
                                    MouseArea {
                                        required property int index
                                        // The column sized: this one at the right edge,
                                        // the one shown before it at the left.
                                        readonly property int col: {
                                            if (index === 1)
                                                return headCell.index;
                                            var c = headCell.index - 1;
                                            while (c >= 0 && !(win.colWidths[c] > 0))
                                                c--;
                                            return c;
                                        }
                                        property real pressX: 0
                                        property real startWidth: 0
                                        property int chars: 0
                                        z: 3
                                        x: index === 1 ? headCell.width - width : 0
                                        width: 4
                                        height: headCell.height
                                        enabled: win.canStyle && col >= 0
                                        visible: enabled
                                        cursorShape: Qt.SplitHCursor
                                        preventStealing: true
                                        onPressed: function(mouse) {
                                            win.commitEditing();
                                            pressX = mapToItem(null, mouse.x, 0).x;
                                            startWidth = win.colWidths[col];
                                            chars = 0;
                                        }
                                        onPositionChanged: function(mouse) {
                                            var by = mapToItem(null, mouse.x, 0).x - pressX;
                                            if (!win.colSizing && Math.abs(by) < 3)
                                                return;
                                            win.colSizing = true;
                                            chars = Math.max(2, Math.min(999,
                                                Math.round((startWidth + by - 14) / metrics.averageCharacterWidth)));
                                            win.previewColWidth(col, chars);
                                        }
                                        onReleased: {
                                            if (win.colSizing)
                                                win.sizeColumn(col, chars);
                                            win.colSizing = false;
                                        }
                                        onCanceled: {
                                            win.colSizing = false;
                                            win.measure();
                                        }
                                        onDoubleClicked: win.sizeColumn(col, 0)
                                    }
                                }
                                Loader {
                                    anchors.fill: parent
                                    active: headCell.renaming
                                    sourceComponent: TextField {
                                        id: nameEditor
                                        font.family: win.font.family
                                        font.features: win.font.features
                                        font.pixelSize: win.fontSize
                                        font.bold: true
                                        color: win.textColor
                                        leftPadding: 7
                                        rightPadding: 7
                                        topPadding: 0
                                        bottomPadding: 0
                                        verticalAlignment: TextInput.AlignVCenter
                                        selectByMouse: true
                                        background: Rectangle {
                                            color: win.pageColor
                                            border.width: 2
                                            border.color: win.accentColor
                                        }
                                        property bool done: false
                                        Component.onCompleted: {
                                            text = headCell.column.name;
                                            forceActiveFocus();
                                            selectAll();
                                        }
                                        // A name that is refused is said why, and the old one stays.
                                        function finish(keep) {
                                            if (done)
                                                return;
                                            done = true;
                                            var name = text.trim();
                                            if (keep && name.length > 0 && name !== headCell.column.name)
                                                win.keeping(0, 0, function() { win.notice = file.renameColumn(win.tab, headCell.index, name); });
                                            headCell.renaming = false;
                                            grid.forceActiveFocus();
                                        }
                                        onTextEdited: win.underscoreSpaces(this)
                                        onAccepted: finish(true)
                                        Keys.onEscapePressed: finish(false)
                                        onActiveFocusChanged: if (!activeFocus) finish(true)
                                        // Any click outside the field commits, whatever it lands on,
                                        // and still goes on to what it landed on.
                                        MouseArea {
                                            parent: win.contentItem
                                            anchors.fill: parent
                                            z: 100000
                                            acceptedButtons: Qt.AllButtons
                                            onPressed: function(mouse) {
                                                mouse.accepted = false;
                                                var p = mapToItem(nameEditor, mouse.x, mouse.y);
                                                if (!nameEditor.contains(p))
                                                    nameEditor.finish(true);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // The rows: one screen of them, not a list as tall as
                    // the sheet (open-a-big-csv D156). A list of millions
                    // of rows is hundreds of millions of pixels tall, and
                    // the scene graph places items in 32-bit floats, which
                    // past 2^24 px land rows and gridlines on steps of 2,
                    // 4, 8 px and more. Here the scroll is a number,
                    // `contentY`, and each row drawn sits within a screen
                    // of the top: the first is at place `first`, `offset`
                    // px up.
                    Item {
                        id: rowsView
                        width: hflick.contentWidth
                        height: hflick.height - win.headerHeight
                        clip: true
                        property real contentY: 0
                        readonly property real originY: 0
                        readonly property real contentHeight: win.topOf(win.shownCount)
                        readonly property int first: win.placeAtY(contentY)
                        readonly property int scrollFirst: Math.max(first, win.frozenRows)
                        readonly property real offset: contentY - win.topOf(first)
                        readonly property int slots: Math.ceil(height / win.rowHeight) + 1
                        // Always a number: NaN, before the sizes are known,
                        // would never equal itself, and set it again forever.
                        function clamp(y) {
                            var most = contentHeight - height;
                            if (!(most > 0))
                                most = 0;
                            if (!(y > 0))
                                return 0;
                            return Math.min(y, most);
                        }
                        function positionViewAtBeginning() {
                            contentY = 0;
                        }
                        // Never past either end, however the scroll was set.
                        onContentYChanged: if (contentY !== clamp(contentY)) contentY = clamp(contentY)
                        onContentHeightChanged: contentY = clamp(contentY)
                        onHeightChanged: contentY = clamp(contentY)

                        // The wheel scrolls; a wheel the cells do not take
                        // comes here. Sideways is the sheet's, left to it.
                        MouseArea {
                            anchors.fill: parent
                            acceptedButtons: Qt.NoButton
                            onWheel: function(wheel) {
                                var dx = wheel.pixelDelta.x !== 0 ? wheel.pixelDelta.x : wheel.angleDelta.x;
                                var dy = wheel.pixelDelta.y !== 0 ? wheel.pixelDelta.y
                                    : wheel.angleDelta.y / 120 * 3 * win.rowHeight;
                                if (Math.abs(dx) > Math.abs(dy)) {
                                    wheel.accepted = false;
                                    return;
                                }
                                rowsView.contentY = rowsView.clamp(rowsView.contentY - dy);
                            }

                        // The frozen rows hide what scrolls under them.
                        Rectangle {
                            visible: win.frozenRows > 0
                            z: 2.5
                            y: 0
                            width: parent.width
                            height: win.topOf(win.frozenRows)
                            color: win.pageColor
                        }

                        Repeater {
                        model: win.frozenRows + Math.max(0, Math.min(rowsView.slots, win.shownCount - rowsView.scrollFirst))
                        delegate: Row {
                            id: rowItem
                            // Which of the rows drawn this is, from the top.
                            required property int index
                            // The place in the list it shows, and the row of
                            // the sheet at that place, which a filter makes
                            // other than the place.
                            // The first rows are pinned where they are; the rest
                            // go on from the first one scrolled to.
                            readonly property bool pinned: index < win.frozenRows
                            readonly property int place: pinned ? index : rowsView.scrollFirst + index - win.frozenRows
                            readonly property int row: win.rowAt(place)
                            y: pinned ? win.topOf(index) : win.topOf(place) - rowsView.contentY
                            height: win.heightOf(pinned ? index : place)
                            // The row holding a cell opened out to its lines
                            // is drawn above the others: a list paints its
                            // delegates in the order it made them, which is
                            // not the order of the rows.
                            z: pinned ? 3 : win.openCell !== null && win.openCell.tab === win.tab
                                && win.openCell.row === rowItem.row ? 2 : 0

                            // The row number.
                            Rectangle {
                                z: 5
                                transform: Translate { x: win.frozenCols > 0 ? hflick.contentX : 0 }
                                width: win.gutterWidth
                                height: rowItem.height
                                color: win.pinnedFill(win.frozenCols > 0, (rowItem.row >= win.selTop && rowItem.row <= win.selBottom)
                                        || win.inExtra(true, rowItem.row)
                                    ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.16)
                                    : win.panelColor)
                                Text {
                                    anchors.centerIn: parent
                                    anchors.horizontalCenterOffset: win.rowCaretWidth / 2
                                    text: rowItem.row
                                    color: win.mutedColor
                                    font.family: win.font.family
                                    font.features: win.font.features
                                    font.pixelSize: win.captionSize
                                }
                                Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: win.lineColor }
                                NoteTip { text: win.noteMap["r:" + rowItem.row] || "" }
                                Rectangle { visible: !!win.rowEnds[rowItem.row]; anchors.bottom: parent.bottom; width: parent.width; height: 2; color: win.blockLineColor }
                                Rectangle { visible: !!win.rowSeams[rowItem.row]; anchors.bottom: parent.bottom; anchors.bottomMargin: 3; width: parent.width; height: 1; color: win.blockLineColor }
                                Rectangle { visible: !!win.rowSeams.lead && rowItem.row === win.firstRow; anchors.top: parent.top; width: parent.width; height: 1; color: win.blockLineColor }
                                Rectangle { visible: !!win.rowSeams.lead && rowItem.row === win.firstRow; anchors.top: parent.top; anchors.topMargin: 3; width: parent.width; height: 1; color: win.blockLineColor }
                                // The caret of a block headed here: open or closed, and
                                // stepped in by how many blocks it is inside.
                                Chevron {
                                    id: rowCaret
                                    readonly property var block: win.rowHeads[rowItem.row]
                                    visible: !!block
                                    z: 3
                                    x: win.rowCaretX(block ? block[2] : 0)
                                    anchors.verticalCenter: parent.verticalCenter
                                    dir: win.isFolded("rows", rowItem.row) ? 90 : 180
                                    MouseArea {
                                        anchors.fill: parent
                                        anchors.margins: -3
                                        cursorShape: Qt.PointingHandCursor
                                        onClicked: function(mouse) {
                                            win.toggleFold("rows", rowItem.row, (mouse.modifiers & Qt.AltModifier) !== 0);
                                        }
                                    }
                                }
                                // Rows copied or cut are marked from their numbers across.
                                readonly property bool marked: win.outline !== null && win.outline.rows
                                    && win.outlineHas(true, rowItem.row)
                                MarkEdge { visible: parent.marked; width: 1; height: parent.height }
                                MarkEdge { visible: parent.marked && win.outlineStarts(true, rowItem.row) && !win.outline.columns; width: parent.width; height: 1 }
                                MarkEdge { visible: parent.marked && win.outlineEnds(true, rowItem.row); anchors.bottom: parent.bottom; width: parent.width; height: 1 }
                                MouseArea {
                                    anchors.fill: parent
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    onPressed: function(mouse) {
                                        if (mouse.button === Qt.RightButton) {
                                            win.openMenu(rowItem.row, -1);
                                            return;
                                        }
                                        // ⌘-click picks rows one by one.
                                        if (mouse.modifiers & Qt.ControlModifier) {
                                            win.addLine(true, rowItem.row, (mouse.modifiers & Qt.ShiftModifier) !== 0);
                                            return;
                                        }
                                        // Select the whole row.
                                        win.commitEditing();
                                        if (!(mouse.modifiers & Qt.ShiftModifier))
                                            win.extraLines = [];
                                        win.byRow = true;
                                        win.byCol = false;
                                        // The cursor waits in the first cell.
                                        win.anchorCol = Math.max(0, win.sheet.columns.length - 1);
                                        win.anchorRow = (mouse.modifiers & Qt.ShiftModifier) ? win.anchorRow : rowItem.row;
                                        win.curCol = 0;
                                        win.curRow = rowItem.row;
                                    }
                                    preventStealing: true
                                    // Drag down the numbers for several rows.
                                    onPositionChanged: function(mouse) {
                                        if (!(pressedButtons & Qt.LeftButton))
                                            return;
                                        var p = mapToItem(rowsView, mouse.x, mouse.y);
                                        win.selectLine(true, win.rowAtY(p.y + rowsView.contentY), true);
                                    }
                                }
                            }

                            Repeater {
                                model: win.sheet.columns.length
                                Rectangle {
                                    id: cellItem
                                    required property int index
                                    readonly property int row: rowItem.row
                                    readonly property var cell: win.cellAt(win.shownRow(row), win.shownColumn(index))
                                    // A closed head shows its summary's values, in italics.
                                    readonly property bool borrowed: win.shownRow(row) !== row || win.shownColumn(index) !== index
                                    readonly property var column: win.sheet.columns[index]
                                    readonly property bool current: win.hasCursor && row === win.curRow && index === win.curCol
                                    readonly property bool selected: (row >= win.selTop && row <= win.selBottom
                                        && index >= win.selLeft && index <= win.selRight)
                                        || win.inExtra(true, row) || win.inExtra(false, index)
                                    // The cursor is outlined only when it is the whole
                                    // selection: a block is shown as a block.
                                    readonly property bool alone: current
                                        && win.selTop === win.selBottom && win.selLeft === win.selRight
                                    // Copied or cut, and not yet done with.
                                    readonly property bool marked: win.isMarked(row, index)
                                    // Bold, italic and heading level: the column's, from its
                                    // header cell, and the row's, from its leftmost cell.
                                    readonly property int style: win.styleOf(column, row, index)
                                    // Where the arrows are pointing a formula reference.
                                    readonly property bool picked: row === win.pickRow && index === win.pickCol
                                    // Referred to by the formula being typed.
                                    readonly property color pickColor: (win.refBoxes.length > 0 && win.refColorAt(row, index)) || "transparent"
                                    readonly property bool inPick: win.refBoxes.length > 0 && win.refColorAt(row, index) !== ""
                                    width: win.colWidths[index] || 0
                                    visible: width > 0
                                    height: rowItem.height
                                    // A cell opened out to its lines is drawn
                                    // over the cells beside it as well as the
                                    // rows below: the lines are longer than
                                    // the cell is wide, and a cell made after
                                    // it would otherwise be drawn over them.
                                    readonly property bool pinnedCol: index < win.frozenCols
                                    z: (pinnedCol ? 4 : 0) + (win.openCell !== null && win.openCell.tab === win.tab
                                        && win.openCell.row === row && win.openCell.col === index ? 1
                                        : (win.editing && current ? 1 : 0))
                                    transform: Translate { x: cellItem.pinnedCol ? hflick.contentX : 0 }
                                    color: pinnedCol ? Qt.tint(win.pageColor, plainColor) : plainColor
                                    readonly property color plainColor: (selected && !alone) || marked
                                        ? Qt.rgba(win.selectionFill.r, win.selectionFill.g, win.selectionFill.b, 0.55)
                                        : win.plotDrawn[index] ? win.plottedTint
                                        : column && column.computed ? win.computedTint : "transparent"

                                    Text {
                                        id: cellText
                                        // Left, right and top, not `fill`:
                                        // filling drives the height from the
                                        // cell, and an opened cell sets its
                                        // own from the lines it holds.
                                        anchors.left: parent.left
                                        anchors.top: parent.top
                                        anchors.topMargin: wrapped ? 4 : 0
                                        anchors.leftMargin: 7 + (cellItem.index === 0 ? win.treeIndent(cellItem.row) : 0)
                                            + (swatch.visible ? swatch.width + 6 : 0)
                                        // The cell's width, less its margins, and the empty
                                        // cells beside it where a long text spills over them.
                                        width: parent.width - anchors.leftMargin - 7 + room
                                        // What a long text does at the edge of its column.
                                        readonly property string flow: win.flowOf(cellItem.column)
                                        readonly property bool wrapped: flow === "wrap" && !!win.rowTops && !!cellItem.cell && !cellItem.cell.n
                                        readonly property bool spills: flow === "" && !!cellItem.cell
                                            && !cellItem.cell.n && !cellItem.cell.e
                                            && win.alignment(cellItem.column ? cellItem.column.align : "", false) === Text.AlignLeft
                                            && implicitWidth > parent.width - anchors.leftMargin - 7
                                        readonly property real room: spills ? win.spillRoom(cellItem.row, cellItem.index) : 0
                                        visible: !(win.editing && cellItem.current) && !swatch.fills
                                        // A cell is one line tall, so one
                                        // holding a newline shows its first
                                        // line until the caret opens it.
                                        readonly property bool lines: !!cellItem.cell
                                            && cellItem.cell.d.indexOf("\n") >= 0
                                        readonly property bool opened: lines && win.openCell !== null
                                            && win.openCell.tab === win.tab
                                            && win.openCell.row === cellItem.row
                                            && win.openCell.col === cellItem.index
                                        // Text written bare is Markdown; in quotes it is as it is.
                                        readonly property bool marked: !!cellItem.cell && cellItem.cell.h !== undefined
                                        // A number shown cut ends in a mark;
                                        // it is drawn apart, in the cell's
                                        // margin, so the digits stay in line.
                                        readonly property bool cut: !marked && !!cellItem.cell && !!cellItem.cell.n
                                            && cellItem.cell.d.length > 1
                                            && cellItem.cell.d.charAt(cellItem.cell.d.length - 1) === "\u00b7"
                                        // A quantity's unit, at the end of what is shown,
                                        // is set in a slightly muted tone, apart from its number.
                                        readonly property string shownText: !cellItem.cell ? ""
                                            : lines && !opened && !wrapped ? cellItem.cell.d.split("\n")[0]
                                            : cut ? cellItem.cell.d.slice(0, -1)
                                            : cellItem.cell.d
                                        // Read once, and never undefined: a binding can run for a
                                        // cell that has just changed before unitSet has caught up.
                                        readonly property string unitText: !!cellItem.cell && !!cellItem.cell.u ? cellItem.cell.u : ""
                                        readonly property bool unitSet: !marked && !lines && unitText.length > 0
                                            && !!cellItem.cell && !cellItem.cell.e
                                            && shownText.length > unitText.length
                                            && shownText.slice(-unitText.length) === unitText
                                        // A currency sign before the number, `€4.50`, is set apart as
                                        // a unit is, after any sign of the number.
                                        readonly property string leadText: !!cellItem.cell && !!cellItem.cell.ul ? cellItem.cell.ul : ""
                                        readonly property int leadAt: !marked && !lines && leadText.length > 0
                                            && !!cellItem.cell && !cellItem.cell.e ? shownText.indexOf(leadText) : -1
                                        readonly property bool leadSet: leadAt >= 0 && leadAt <= 1
                                        function escaped(t) {
                                            return t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
                                        }
                                        function muted(t) {
                                            return "<font color=\"" + win.unitColor + "\">" + escaped(t) + "</font>";
                                        }
                                        function unitMarkup() {
                                            var t = shownText, tail = "";
                                            if (unitSet) {
                                                tail = muted(unitText);
                                                t = t.slice(0, -unitText.length);
                                            }
                                            if (leadSet && leadAt + leadText.length <= t.length)
                                                return escaped(t.slice(0, leadAt)) + muted(leadText)
                                                    + escaped(t.slice(leadAt + leadText.length)) + tail;
                                            return escaped(t) + tail;
                                        }
                                        // Styled text has no `<code>`: it is set in
                                        // teletype, in the code color.
                                        text: marked ? cellItem.cell.h
                                                .replace(/<code>/g, "<tt><font color=\"" + win.codeColor + "\">")
                                                .replace(/<\/code>/g, "</font></tt>")
                                            : unitSet || leadSet ? unitMarkup()
                                            : shownText
                                        textFormat: marked || unitSet || leadSet ? Text.StyledText : Text.PlainText
                                        // Opened, it is drawn over the rows
                                        // below rather than growing the row.
                                        height: opened ? Math.max(parent.height, contentHeight + 6) : wrapped ? parent.height - 4 : parent.height
                                        z: opened ? 30 : 0
                                        verticalAlignment: opened || wrapped ? Text.AlignTop : Text.AlignVCenter
                                        linkColor: win.accentColor
                                        clip: marked || flow === "clip"
                                        wrapMode: wrapped ? Text.Wrap : Text.NoWrap
                                        maximumLineCount: 100000
                                        color: cellItem.cell && cellItem.cell.e ? win.errorColor
                                            : cellItem.cell && cellItem.cell.b ? win.mutedColor : win.textColor
                                        font.family: win.font.family
                                        font.features: win.font.features
                                        font.pixelSize: win.fontSize * win.levelScale((cellItem.style >> 2) & 7)
                                        font.bold: (cellItem.style & 1) !== 0
                                        font.italic: (cellItem.style & 2) !== 0 || cellItem.borrowed
                                        horizontalAlignment: win.alignment(cellItem.column ? cellItem.column.align : "",
                                            cellItem.cell && cellItem.cell.n)
                                        // Opened, every line is shown whole;
                                        // closed, the one line is cut to fit.
                                        elide: opened || flow === "clip" ? Text.ElideNone : Text.ElideRight
                                    }

                                    // The color a `Color` cell holds, beside its text,
                                    // or by the format `fill` in place of it.
                                    Rectangle {
                                        id: swatch
                                        readonly property bool fills: !!cellItem.cell && !!cellItem.cell.c
                                            && !!cellItem.column && cellItem.column.format === "fill"
                                        visible: !!cellItem.cell && !!cellItem.cell.c && !(win.editing && cellItem.current)
                                        anchors.left: parent.left
                                        // Inset, so a selection shows round a filled cell.
                                        anchors.leftMargin: (fills ? 3 : 7) + (cellItem.index === 0 ? win.treeIndent(cellItem.row) : 0)
                                        anchors.verticalCenter: parent.verticalCenter
                                        width: fills ? parent.width - anchors.leftMargin - 3 : win.fontSize
                                        height: fills ? parent.height - 6 : win.fontSize
                                        radius: 2
                                        color: visible ? cellItem.cell.c : "transparent"
                                        border.width: 1
                                        border.color: Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.3)
                                    }

                                    // The mark of a number shown cut: faint, and in the
                                    // margin beside the digits rather than among them.
                                    Text {
                                        visible: cellText.cut && cellText.visible
                                        anchors.right: parent.right
                                        anchors.rightMargin: 1
                                        anchors.verticalCenter: parent.verticalCenter
                                        text: "\u00b7"
                                        color: win.mutedColor
                                        opacity: 0.7
                                        font.family: win.font.family
                                        font.features: win.font.features
                                        font.pixelSize: win.fontSize
                                    }

                                    // Behind an opened cell, so the rows it
                                    // is drawn over are set back and its
                                    // lines can be read.
                                    Rectangle {
                                        visible: cellText.opened
                                        anchors.left: parent.left
                                        anchors.top: parent.top
                                        // As wide as the longest line, which
                                        // runs past the cell's own edge: the
                                        // backing stops where the lines do,
                                        // not where the column does.
                                        width: Math.max(parent.width, cellText.contentWidth + 14)
                                        height: cellText.height
                                        z: 29
                                        color: win.overColor
                                        border.width: 1
                                        border.color: win.lineColor
                                    }

                                    // A cell holding more lines than it shows
                                    // says so, and the caret opens it.
                                    Text {
                                        visible: cellText.lines && !(win.editing && cellItem.current)
                                        anchors.right: parent.right
                                        anchors.rightMargin: 2
                                        anchors.verticalCenter: parent.verticalCenter
                                        z: 31
                                        text: cellText.opened ? "\u2303" : "\u2304"
                                        color: win.mutedColor
                                        font.family: win.font.family
                                        font.pixelSize: win.captionSize
                                        MouseArea {
                                            anchors.fill: parent
                                            anchors.margins: -4
                                            cursorShape: Qt.PointingHandCursor
                                            onClicked: win.openCellAt(cellItem.row, cellItem.index)
                                        }
                                    }

                                    Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: win.lineColor }
                                ColBox { col: index }
                                Rectangle { visible: !!win.colSeams[index]; anchors.right: parent.right; anchors.rightMargin: 3; width: 1; height: parent.height; color: win.blockLineColor }
                                Rectangle { visible: !!win.colSeams.lead && index === win.firstCol; anchors.left: parent.left; width: 1; height: parent.height; color: win.blockLineColor }
                                Rectangle { visible: !!win.colSeams.lead && index === win.firstCol; anchors.left: parent.left; anchors.leftMargin: 3; width: 1; height: parent.height; color: win.blockLineColor }
                                    Rectangle { anchors.bottom: parent.bottom; width: parent.width; height: 1; color: win.lineColor }
                                    RowBox { row: cellItem.row; first: cellItem.index === win.firstCol; last: cellItem.index === win.lastCol }
                                    Rectangle { visible: !!win.rowSeams[row]; anchors.bottom: parent.bottom; anchors.bottomMargin: 3; width: parent.width; height: 1; color: win.blockLineColor }
                                    Rectangle { visible: !!win.rowSeams.lead && row === win.firstRow; anchors.top: parent.top; width: parent.width; height: 1; color: win.blockLineColor }
                                    Rectangle { visible: !!win.rowSeams.lead && row === win.firstRow; anchors.top: parent.top; anchors.topMargin: 3; width: parent.width; height: 1; color: win.blockLineColor }
                                    // The outline of what was copied or cut.
                                    // Copied is outlined, cut is dashed.
                                    MarkEdge { visible: cellItem.marked && win.outlineStarts(true, cellItem.row) && !win.outline.columns; width: parent.width; height: 1 }
                                    MarkEdge { visible: cellItem.marked && win.outlineEnds(true, cellItem.row); anchors.bottom: parent.bottom; width: parent.width; height: 1 }
                                    MarkEdge { visible: cellItem.marked && win.outlineStarts(false, cellItem.index) && !win.outline.rows; width: 1; height: parent.height }
                                    MarkEdge { visible: cellItem.marked && win.outlineEnds(false, cellItem.index); anchors.right: parent.right; width: 1; height: parent.height }
                                    Rectangle {
                                        anchors.fill: parent
                                        visible: cellItem.alone
                                        color: "transparent"
                                        border.width: 2
                                        border.color: win.accentColor
                                    }
                                    Rectangle {
                                        anchors.fill: parent
                                        visible: cellItem.inPick
                                        color: Qt.rgba(cellItem.pickColor.r, cellItem.pickColor.g, cellItem.pickColor.b, 0.22)
                                        border.width: 2
                                        border.color: cellItem.pickColor
                                    }
                                    Rectangle {
                                        anchors.fill: parent
                                        visible: cellItem.picked
                                        color: "transparent"
                                        border.width: 2
                                        border.color: win.accentColor
                                        opacity: 0.6
                                    }

                                    NoteTip { text: cellItem.column ? win.noteMap["x:" + cellItem.column.name + ":" + cellItem.row] || "" : "" }
                                    MouseArea {
                                        id: cellArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                                        // A drag selects or picks: the views do not take it to scroll.
                                        preventStealing: true
                                        property bool picking: false
                                        // Why the cell failed, or a number shown with fewer
                                        // digits than it has, in full; or what is cut off at
                                        // the cell's edge, except in a String column, where
                                        // text running past the edge is what is expected.
                                        // Said in the footer while the pointer is on it.
                                        readonly property string said: cellItem.cell
                                            ? cellItem.cell.e || cellItem.cell.x
                                                || (cellText.truncated && !(cellItem.column && cellItem.column.type === "String")
                                                    ? cellItem.cell.d : "")
                                            : ""
                                        readonly property bool failed: !!cellItem.cell && !!cellItem.cell.e
                                        function say() { win.hover(cellArea, (containsMouse || cellItem.current) && !cellMenu.visible ? said : "", failed); }
                                        onContainsMouseChanged: say()
                                        // The cell the cursor is on says it too, not only the pointer.
                                        Connections { target: cellItem; function onCurrentChanged() { cellArea.say(); } }
                                        onSaidChanged: say()
                                        Component.onDestruction: win.hover(cellArea, "", false)
                                        // An error is also floated beside the cell, for the
                                        // pointer resting on it or the cursor selecting it.
                                        // So is what a click on a web link does.
                                        readonly property bool previewable: /^https?:/i.test(link)
                                        ToolTip.visible: !cellMenu.visible && !win.editing
                                            && (failed ? containsMouse || cellItem.current : previewable)
                                        ToolTip.delay: containsMouse ? 400 : 0
                                        // The text stands whether or not there is a link:
                                        // one that changes as the tip is asked for comes
                                        // too late to be shown.
                                        ToolTip.text: failed ? cellItem.cell.e
                                            : (Qt.platform.os === "osx" ? "\u2318" : "Ctrl") + "-click to open"
                                        // A link in the cell under the pointer, opened with Ctrl and a click.
                                        readonly property string link: containsMouse
                                            ? cellText.linkAt(mouseX - cellText.x, mouseY - cellText.y) : ""
                                        cursorShape: link.length > 0 ? Qt.PointingHandCursor : Qt.ArrowCursor
                                        onPressed: function(mouse) {
                                            if (mouse.button === Qt.RightButton) {
                                                win.openMenu(cellItem.row, cellItem.index);
                                                return;
                                            }
                                            // While a formula is typed, a click picks this cell,
                                            // a drag a range, and Ctrl adds one more to a list.
                                            picking = win.canPick();
                                            if (picking) {
                                                // On a cell a reference already reads, the press
                                                // takes hold of that reference to move it; Ctrl
                                                // or Alt asks for another one.
                                                var held = (mouse.modifiers & (Qt.ControlModifier | Qt.AltModifier)) === 0
                                                    ? win.refBoxAt(cellItem.row, cellItem.index) : null;
                                                if (held) {
                                                    win.grabRef(cellItem.row, cellItem.index, held);
                                                    return;
                                                }
                                                win.pickPress(cellItem.row, cellItem.index,
                                                    (mouse.modifiers & Qt.AltModifier) !== 0,
                                                    (mouse.modifiers & Qt.ControlModifier) !== 0);
                                                return;
                                            }
                                            if (link.length > 0 && (mouse.modifiers & Qt.ControlModifier)) {
                                                win.openLink(link);
                                                return;
                                            }
                                            if (win.editing)
                                                win.commitEditing();
                                            if (mouse.button === Qt.LeftButton)
                                                win.closeMeta();
                                            grid.forceActiveFocus();
                                            win.selectCell(cellItem.row, cellItem.index, mouse.modifiers & Qt.ShiftModifier);
                                        }
                                        // A pick by the mouse is done when it is let go: the
                                        // arrows start afresh from the edited cell.
                                        onReleased: if (picking) win.stopPicking()
                                        onPositionChanged: function(mouse) {
                                            if (!(pressedButtons & Qt.LeftButton))
                                                return;
                                            // Drag to extend the selection, or the pick.
                                            var p = mapToItem(rowsView, mouse.x, mouse.y);
                                            var r = win.rowAtY(p.y + rowsView.contentY);
                                            var x = p.x - win.gutterWidth;
                                            var c = 0;
                                            while (c < win.colWidths.length - 1 && x > win.colWidths[c]) {
                                                x -= win.colWidths[c];
                                                c++;
                                            }
                                            if (picking)
                                                win.pickDrag(r, c);
                                            else
                                                win.selectCell(r, c, true);
                                        }
                                        onDoubleClicked: function(mouse) {
                                            if (mouse.button === Qt.LeftButton && !picking)
                                                win.startEditing(null);
                                        }
                                    }

                                    Loader {
                                        // Text too wide for the cell carries on
                                        // over the cells to the right, on an
                                        // opaque ground (the editor's own).
                                        anchors.left: parent.left
                                        anchors.top: parent.top
                                        anchors.bottom: parent.bottom
                                        width: item ? Math.max(parent.width, item.contentWidth + item.leftPadding + item.rightPadding + 4) : parent.width
                                        active: win.editing && cellItem.current
                                        readonly property real overhang: active && cellItem.index === win.colWidths.length - 1
                                            ? Math.max(0, width - parent.width) : 0
                                        onOverhangChanged: win.editSpill = overhang
                                        Component.onDestruction: win.editSpill = 0
                                        // A `TextArea`, a cell being able to
                                        // hold a newline: the box at the top
                                        // echoes the text, so opening it shows
                                        // every line while one is typed here.
                                        sourceComponent: TextArea {
                                            font.family: win.font.family
                                            font.features: win.font.features
                                            font.pixelSize: win.fontSize
                                            color: win.textColor
                                            leftPadding: 7
                                            rightPadding: 7
                                            topPadding: 0
                                            bottomPadding: 0
                                            verticalAlignment: TextEdit.AlignVCenter
                                            wrapMode: TextEdit.NoWrap
                                            selectByMouse: true
                                            id: cellEdit
                                            RefMarks { edit: cellEdit }
                                            background: Rectangle {
                                                color: win.pageColor
                                                border.width: 2
                                                border.color: win.accentColor
                                            }
                                            property bool done: false
                                            // The arrow key last pressed with nowhere further to go:
                                            // pressed again it leaves the cell. 0 for none.
                                            property int nudged: 0
                                            // The box at the top echoes the text and where the cursor is in it.
                                            onTextChanged: if (!formulaField.activeFocus) {
                                                formulaField.text = text;
                                                formulaField.cursorPosition = cursorPosition;
                                            }
                                            onCursorPositionChanged: {
                                                nudged = 0;
                                                // The text may not have reached the box yet:
                                                // keep the caret inside what it holds.
                                                if (!formulaField.activeFocus)
                                                    formulaField.cursorPosition = Math.min(cursorPosition, formulaField.length);
                                            }
                                            Component.onDestruction: if (win.editor === this) win.editor = null
                                            Component.onCompleted: {
                                                win.editor = this;
                                                // Typing started the edit: replace. Otherwise edit the source.
                                                text = win.editSeed !== null && win.editSeed !== undefined && win.editSeed.length > 0
                                                    ? win.editSeed : (cellItem.cell ? cellItem.cell.s : "");
                                                forceActiveFocus();
                                                if (!(win.editSeed && win.editSeed.length > 0))
                                                    selectAll();
                                                else
                                                    cursorPosition = text.length;
                                            }
                                            function finish(dRow, dCol) {
                                                if (done)
                                                    return;
                                                done = true;
                                                win.commit(text, dRow, dCol);
                                            }
                                            Keys.onTabPressed: finish(0, 1)
                                            Keys.onBacktabPressed: finish(0, -1)
                                            // Escape takes back a pick under way, else the edit.
                                            Keys.onEscapePressed: {
                                                if (win.cancelPick())
                                                    return;
                                                done = true;
                                                win.stopEditing();
                                            }
                                            onActiveFocusChanged: if (!activeFocus) finish(0, 0)
                                            // In a formula, the arrows pick a cell's reference
                                            // where one may go, and with Alt anywhere, by row
                                            // number: Shift picks a range, Ctrl goes to the end.
                                            // Elsewhere they move in the text, and pressed twice
                                            // with nowhere further to go leave the cell for the grid.
                                            Keys.priority: Keys.BeforeItem
                                            Keys.onPressed: function(event) {
                                                // Ctrl+Enter puts in a row only from the grid, not mid-edit.
                                                if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                                                        && (event.modifiers & Qt.ControlModifier)) {
                                                    event.accepted = true;
                                                    return;
                                                }
                                                // Enter while the arrows are picking takes the reference
                                                // as it stands and goes on typing: the next one writes
                                                // the cell.
                                                if ((event.key === Qt.Key_Return || event.key === Qt.Key_Enter)
                                                        && win.pickRow >= 0) {
                                                    event.accepted = true;
                                                    win.stopPicking();
                                                    return;
                                                }
                                                // Alt+Enter writes a newline into the cell, which the
                                                // file holds as `"A\nB"`; the box opens to show the
                                                // lines, the cell itself being one line tall. Plain
                                                // Enter writes the cell, as it always has.
                                                if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                                    event.accepted = true;
                                                    if (event.modifiers & Qt.AltModifier) {
                                                        insert(cursorPosition, "\n");
                                                        win.formulaOpen = true;
                                                    } else {
                                                        finish(1, 0);
                                                    }
                                                    return;
                                                }
                                                var shift = (event.modifiers & Qt.ShiftModifier) !== 0;
                                                var d = event.key === Qt.Key_Up ? [-1, 0]
                                                    : event.key === Qt.Key_Down ? [1, 0]
                                                    : event.key === Qt.Key_Left ? [0, -1]
                                                    : event.key === Qt.Key_Right ? [0, 1] : null;
                                                if (d) {
                                                    var picks = (event.modifiers & Qt.AltModifier) ? win.canPick() : win.arrowPicks();
                                                    if (picks && win.pickArrow(d[0], d[1], (event.modifiers & Qt.AltModifier) !== 0, shift,
                                                            (event.modifiers & Qt.ControlModifier) !== 0)) {
                                                        nudged = 0;
                                                        event.accepted = true;
                                                        return;
                                                    }
                                                    // Up and Down have nowhere to go in the cell's one
                                                    // line, and so write what is typed and select the
                                                    // cell above or below, as Enter and Tab do. Left at
                                                    // the start of the text or Right at its end have
                                                    // nowhere further: the first press stays where it
                                                    // is; the same key pressed again does the same.
                                                    // Held down, it does neither.
                                                    if ((event.modifiers & (Qt.ShiftModifier | Qt.ControlModifier | Qt.AltModifier)) === 0
                                                            && (d[0] !== 0 || (selectedText.length === 0
                                                                && cursorPosition === (d[1] < 0 ? 0 : text.length)))) {
                                                        event.accepted = true;
                                                        if (!event.isAutoRepeat) {
                                                            if (nudged === event.key || (d[0] !== 0 && text.indexOf("\n") < 0))
                                                                finish(d[0], d[1]);
                                                            else
                                                                nudged = event.key;
                                                        }
                                                        return;
                                                    }
                                                    nudged = 0;
                                                    event.accepted = false;
                                                    return;
                                                }
                                                // A modifier on its own leaves a pick going.
                                                if ([Qt.Key_Shift, Qt.Key_Alt, Qt.Key_Control, Qt.Key_Meta].indexOf(event.key) < 0) {
                                                    win.stopPicking();
                                                    nudged = 0;
                                                }
                                                event.accepted = false;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        }
                        }
                    }
                }
            }

            // A click beside the columns or below the rows deselects.
            MouseArea {
                id: beside
                visible: hflick.visible
                // Never over the frozen columns, which stay as the rest goes.
                x: Math.min(hflick.width, Math.max(win.frozenCols > 0 ? win.frozenEdge : 0,
                    win.gutterWidth + win.totalWidth - hflick.contentX))
                width: hflick.width - x
                height: hflick.height
                onPressed: {
                    win.commitEditing();
                    win.deselect();
                }
            }
            MouseArea {
                visible: hflick.visible
                y: Math.min(hflick.height, win.headerHeight + rowsView.contentHeight - rowsView.contentY)
                width: beside.x
                height: hflick.height - y
                onPressed: {
                    win.commitEditing();
                    win.deselect();
                }
            }

            ScrollBar {
                id: vbar
                anchors.right: parent.right
                anchors.top: parent.top
                anchors.topMargin: win.headerHeight
                anchors.bottom: parent.bottom
                anchors.bottomMargin: hbar.needed ? hbar.height : 0
                policy: ScrollBar.AsNeeded
                // The rows' own scroll, which no Flickable keeps (D156). The
                // handle stays big enough to take hold of on millions of rows.
                minimumSize: 0.04
                size: rowsView.contentHeight > 0 ? Math.min(1, rowsView.height / rowsView.contentHeight) : 1
                Binding on position {
                    when: !vbar.pressed
                    value: rowsView.contentHeight > 0 ? rowsView.contentY / rowsView.contentHeight : 0
                    restoreMode: Binding.RestoreNone
                }
                onPositionChanged: if (pressed) rowsView.contentY = rowsView.clamp(position * rowsView.contentHeight)
            }

            ScrollBar {
                id: hbar
                // The bar takes no room until the sheet is wider than the view.
                readonly property bool needed: size < 1
                onPressedChanged: if (!pressed) Qt.callLater(win.snapX)
                anchors.left: parent.left
                anchors.right: parent.right
                anchors.rightMargin: vbar.width
                anchors.bottom: parent.bottom
                orientation: Qt.Horizontal
                policy: ScrollBar.AsNeeded
            }

            // Rows past the sample of a file still being copied: the grid
            // ends at the sample, and this says there is more to come.
            Rectangle {
                id: loadingMore
                visible: win.sheet.sampled === true
                anchors.horizontalCenter: parent.horizontalCenter
                anchors.bottom: parent.bottom
                anchors.bottomMargin: hbar.needed ? hbar.height + 8 : 8
                radius: height / 2
                color: win.overColor
                border.color: win.lineColor
                width: loadingRow.implicitWidth + 24
                height: loadingRow.implicitHeight + 10
                opacity: 0.95
                Row {
                    id: loadingRow
                    anchors.centerIn: parent
                    spacing: 8
                    BusyIndicator {
                        running: loadingMore.visible
                        height: loadingText.implicitHeight + 4
                        width: height
                        padding: 0
                        Material.accent: win.accentColor
                    }
                    Text {
                        id: loadingText
                        anchors.verticalCenter: parent.verticalCenter
                        text: "Showing the first " + win.sheet.nrows
                            + " rows — loading the rest…"
                        color: win.mutedColor
                        font.family: win.font.family
                        font.pixelSize: win.captionSize
                    }
                }
            }
        }

        // The source: the file as it is written, to read and to edit. An
        // edit is taken when the source is left, saved or closed.
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            visible: win.showSource
            spacing: 0

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: win.fontSize * 2 + 10
                color: win.panelColor

                RowLayout {
                    anchors.fill: parent
                    anchors.leftMargin: 12
                    anchors.rightMargin: 6
                    spacing: 10

                    Text {
                        text: "Source"
                        color: win.mutedColor
                        font: win.font
                        elide: Text.ElideMiddle
                        Layout.fillWidth: true
                    }
                    FooterButton { label: "\u00d7"; onClicked: win.viewSource(false) }
                }

                Rectangle {
                    anchors.bottom: parent.bottom
                    width: parent.width
                    height: 1
                    color: win.lineColor
                }
            }

            Flickable {
                id: sourceFlick
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                ScrollBar.horizontal: ScrollBar { policy: ScrollBar.AsNeeded }

                TextArea.flickable: TextArea {
                    id: sourceText
                    // `win.snap` is read so that an edit rewrites the text.
                    text: win.showSource && win.snap ? file.sourceText() : ""
                    selectByMouse: true
                    // A long line, a note above all, wraps to the window.
                    wrapMode: TextEdit.Wrap
                    textFormat: TextEdit.PlainText
                    color: win.textColor
                    font: win.font
                    leftPadding: sourceGutter.width + 10
                    rightPadding: 12
                    background: null
                    Keys.onEscapePressed: win.viewSource(false)
                    // The line numbers, kept at the left as the text scrolls across.
                    Rectangle {
                        id: sourceGutter
                        readonly property real lineHeight: sourceText.lineCount > 0
                            ? (sourceText.contentHeight / sourceText.lineCount) : 0
                        // A number for each line of the file, and a blank for each
                        // row a long one wraps on to, so that they stay level.
                        readonly property string numberText: {
                            var t = sourceText.text, w = sourceText.width, h = sourceText.contentHeight;
                            var lines = t.split("\n"), out = [], pos = 0, lh = lineHeight;
                            for (var i = 0; i < lines.length; i++) {
                                var end = pos + lines[i].length;
                                var rows = 1;
                                if (lh > 0 && lines[i].length > 0)
                                    rows = Math.max(1, Math.round((sourceText.positionToRectangle(end).y - sourceText.positionToRectangle(pos).y) / lh) + 1);
                                out.push(i + 1);
                                for (var k = 1; k < rows; k++) out.push("");
                                pos = end + 1;
                            }
                            return out.join("\n");
                        }
                        x: sourceFlick.contentX
                        width: numbers.implicitWidth + 20
                        height: Math.max(sourceText.height, sourceFlick.height)
                        color: win.panelColor
                        Text {
                            id: numbers
                            x: 8
                            y: sourceText.topPadding
                            width: implicitWidth
                            horizontalAlignment: Text.AlignRight
                            color: win.mutedColor
                            font: win.font
                            lineHeightMode: Text.FixedHeight
                            lineHeight: sourceGutter.lineHeight
                            text: sourceGutter.numberText
                        }
                        Rectangle { anchors.right: parent.right; width: 1; height: parent.height; color: win.lineColor }
                    }
                    // Another window, or a dialog, sees the file as edited.
                    onActiveFocusChanged: if (!activeFocus) win.applySource()
                }
            }
        }

        // Footer: sheet tabs on the left, actions and status on the right.
        Rectangle {
            id: footerBar
            Layout.fillWidth: true
            Layout.preferredHeight: win.fontSize * 2 + 10
            color: win.panelColor
            // Too narrow for the tabs and every button: the four that add
            // something are tucked in at the right end of the tabs, which
            // scroll, and the bar keeps `fn()`, `</>` and `?`. Worked out from
            // what each takes by itself, so that moving the buttons does not
            // change the answer.
            readonly property real needed: tabRow.tabsWidth + 18
                + 2 * (arrowLeft.implicitWidth + footerRow.spacing)
                + addSheetButton.implicitWidth + addRowButton.implicitWidth
                + addColumnButton.implicitWidth + addConstantButton.implicitWidth
                + fnButton.implicitWidth + sourceButton.implicitWidth + helpButton.implicitWidth
                + 8 * footerRow.spacing
            readonly property bool narrow: needed > width

            Rectangle { width: parent.width; height: 1; color: win.lineColor }

            RowLayout {
                id: footerRow
                anchors.fill: parent
                anchors.leftMargin: 6
                anchors.rightMargin: 12
                spacing: 2

                FooterButton {
                    id: arrowLeft
                    label: "\u2039"
                    quiet: true
                    visible: tabStrip.scrolls
                    enabled: tabStrip.contentX > 0
                    onClicked: tabStrip.step(-1)
                }

                // The tabs, which scroll when there are more of them than
                // the bar has room for: the one shown is kept in view.
                Flickable {
                    id: tabStrip
                    Layout.fillWidth: true
                    Layout.fillHeight: true
                    Layout.preferredWidth: tabRow.implicitWidth
                    Layout.maximumWidth: tabRow.implicitWidth
                    contentWidth: tabRow.implicitWidth
                    clip: true
                    flickableDirection: Flickable.HorizontalFlick
                    boundsBehavior: Flickable.StopAtBounds
                    readonly property bool scrolls: contentWidth > width + 1
                    readonly property real furthest: Math.max(0, contentWidth - width)
                    // An arrow moves it by most of what is in view.
                    function step(by) {
                        contentX = Math.max(0, Math.min(furthest, contentX + by * Math.max(40, width * 0.8)));
                    }
                    // Enough of the tab shown to see it all, and no more.
                    function reveal() {
                        var item = tabRepeater.itemAt(win.tab);
                        if (!item)
                            return;
                        var x = item.x < contentX ? item.x
                            : item.x + item.width > contentX + width ? item.x + item.width - width
                            : contentX;
                        contentX = Math.max(0, Math.min(furthest, x));
                    }
                    readonly property int shown: win.tab
                    onShownChanged: Qt.callLater(reveal)
                    onWidthChanged: Qt.callLater(reveal)
                    // A sheet added, taken away or renamed changes how much
                    // room the tabs take.
                    onContentWidthChanged: Qt.callLater(reveal)
                    Component.onCompleted: Qt.callLater(reveal)

                    RowLayout {
                        id: tabRow
                        height: tabStrip.height
                        width: implicitWidth
                        spacing: 2
                        // The tab being dragged, or -1, and the gap it is over:
                        // 0 is before the first sheet, and the number of sheets
                        // is after the last.
                        property int dragFrom: -1
                        property int gap: -1
                        // What the tabs take by themselves, without the buttons
                        // that may be tucked in after them.
                        readonly property real tabsWidth: {
                            var w = 0;
                            for (var i = 0; i < tabRepeater.count; i++) {
                                var item = tabRepeater.itemAt(i);
                                if (item)
                                    w += item.width + spacing;
                            }
                            return w;
                        }
                        // Where the pointer is along the visible part of the bar
                        // while a tab is dragged: the tabs scroll when it comes
                        // near either end (gui-tab-drag-scroll).
                        property real dragViewX: 0
                        Timer {
                            interval: 30
                            repeat: true
                            running: tabRow.dragFrom >= 0 && tabStrip.scrolls
                            onTriggered: {
                                var edge = Math.min(48, tabStrip.width / 4);
                                var vx = tabRow.dragViewX;
                                var by = vx < edge ? -(edge - vx) / 3
                                    : vx > tabStrip.width - edge ? (vx - (tabStrip.width - edge)) / 3 : 0;
                                if (by === 0)
                                    return;
                                var to = Math.max(0, Math.min(tabStrip.furthest, tabStrip.contentX + by));
                                if (to === tabStrip.contentX)
                                    return;
                                tabStrip.contentX = to;
                                // The pointer is still, but the tabs under it are not.
                                tabRow.gap = tabRow.gapAt(vx + to);
                            }
                        }
                        readonly property int sheets: {
                            var n = 0;
                            while (n < win.tabs.length && !win.tabs[n].isConsts)
                                n++;
                            return n;
                        }
                        // The gap for a pointer at `x` along the row: before the
                        // first tab whose middle it has not passed. The constants
                        // stay last, so it never goes past the sheets.
                        function gapAt(x) {
                            for (var i = 0; i < sheets; i++) {
                                var item = tabRepeater.itemAt(i);
                                if (item && x < item.x + item.width / 2)
                                    return i;
                            }
                            return sheets;
                        }
                        Repeater {
                            id: tabRepeater
                            model: win.tabs.length
                            FooterButton {
                                id: tabButton
                                required property int index
                                // A table's rows are in a Parquet file, not in this
                                // one: its tab is marked, and says which file.
                                readonly property string from: win.tabs[index].from || ""
                                label: (from ? "\u25A4 " : "") + win.tabs[index].name
                                tip: from ? from + ", " + win.tabs[index].nrows
                                    + (win.tabs[index].nrows === 1 ? " row" : " rows") + ", read-only" : ""
                                active: index === win.tab && !win.showSource
                                // The whole sheet copied or cut, outlined here too.
                                readonly property bool marked: win.sheetMark !== null && win.sheetMark.tab === index
                                MarkEdge { visible: tabButton.marked; dashed: win.sheetMark !== null && win.sheetMark.cut; width: parent.width; height: 1 }
                                MarkEdge { visible: tabButton.marked; dashed: win.sheetMark !== null && win.sheetMark.cut; anchors.bottom: parent.bottom; width: parent.width; height: 1 }
                                MarkEdge { visible: tabButton.marked; dashed: win.sheetMark !== null && win.sheetMark.cut; width: 1; height: parent.height }
                                MarkEdge { visible: tabButton.marked; dashed: win.sheetMark !== null && win.sheetMark.cut; anchors.right: parent.right; width: 1; height: parent.height }
                                // Read by the formula being edited, in its color.
                                readonly property string readColor: win.refBoxes.length > 0
                                    ? win.refColorOfSheet(win.tabs[index].name) : ""
                                Rectangle {
                                    visible: tabButton.readColor !== ""
                                    anchors.bottom: parent.bottom
                                    anchors.left: parent.left
                                    anchors.right: parent.right
                                    height: 3
                                    color: tabButton.readColor || "transparent"
                                }
                                onClicked: {
                                    win.viewSource(false);
                                    win.switchTab(index);
                                }
                                // Dragged along the row to another place among the
                                // sheets; a click that does not move is still a click.
                                opacity: dragger.active ? 0.5 : 1
                                // Where the tab being dragged would land: a line in
                                // the gap nearest the pointer, which is the left of a
                                // tab, or the right of the last sheet. Drawn by the tab
                                // beside the gap, so it stays with it.
                                readonly property bool landing: tabRow.dragFrom >= 0
                                    && tabRow.gap !== tabRow.dragFrom && tabRow.gap !== tabRow.dragFrom + 1
                                Rectangle {
                                    visible: tabButton.landing && tabRow.gap === tabButton.index
                                    x: tabButton.index === 0 ? 0 : -2
                                    y: 3
                                    width: 2
                                    height: parent.height - 6
                                    radius: 1
                                    color: win.accentColor
                                    z: 2
                                }
                                Rectangle {
                                    visible: tabButton.landing && tabRow.gap === tabRow.sheets
                                        && tabButton.index === tabRow.sheets - 1
                                    x: parent.width - 2
                                    y: 3
                                    width: 2
                                    height: parent.height - 6
                                    radius: 1
                                    color: win.accentColor
                                    z: 2
                                }
                                DragHandler {
                                    id: dragger
                                    target: null
                                    acceptedButtons: Qt.LeftButton
                                    yAxis.enabled: false
                                    enabled: !win.tabs[tabButton.index].isConsts && win.renamingTab !== tabButton.index
                                    onActiveChanged: {
                                        if (active) {
                                            tabRow.dragFrom = tabButton.index;
                                            tabRow.gap = tabButton.index;
                                        } else {
                                            // Taking the tab out leaves the gaps after
                                            // it one place nearer the front.
                                            var from = tabRow.dragFrom, gap = tabRow.gap;
                                            tabRow.dragFrom = -1;
                                            tabRow.gap = -1;
                                            win.dropTab(from, gap > from ? gap - 1 : gap);
                                        }
                                    }
                                    onCentroidChanged: {
                                        if (!active)
                                            return;
                                        var x = tabButton.mapToItem(tabRow, centroid.position.x, 0).x;
                                        tabRow.dragViewX = x - tabStrip.contentX;
                                        tabRow.gap = tabRow.gapAt(x);
                                    }
                                }
                                // Double-clicked, a sheet's name is typed over in place,
                                // as from F2. The first click has made it the sheet
                                // shown; the constants have no name to change.
                                onDoubleClicked: {
                                    if (win.tabs[index].isConsts)
                                        return;
                                    win.viewSource(false);
                                    win.switchTab(index);
                                    // After the click's own focus change, which would
                                    // otherwise take the keyboard back from the box.
                                    Qt.callLater(function() { win.renamingTab = index; });
                                }
                                // The tab's own menu: the sheet shown stays as it is,
                                // so that this one can be opened in a window beside it.
                                onRightClicked: {
                                    tabMenu.index = index;
                                    tabMenu.popup();
                                }
                                // Renamed in place, from F2 with the whole sheet selected.
                                Loader {
                                    anchors.verticalCenter: parent.verticalCenter
                                    height: parent.height
                                    active: win.renamingTab === tabButton.index
                                    sourceComponent: TextField {
                                        id: tabEditor
                                        font.family: win.font.family
                                        font.features: win.font.features
                                        font.pixelSize: win.smallSize
                                        font.bold: true
                                        color: win.textColor
                                        width: Math.max(tabButton.width, contentWidth + leftPadding + rightPadding + 4)
                                        leftPadding: 10
                                        rightPadding: 10
                                        topPadding: 0
                                        bottomPadding: 0
                                        verticalAlignment: TextInput.AlignVCenter
                                        selectByMouse: true
                                        background: Rectangle {
                                            color: win.pageColor
                                            radius: 4
                                            border.width: 2
                                            border.color: win.accentColor
                                        }
                                        property bool done: false
                                        Component.onCompleted: {
                                            text = win.tabs[tabButton.index].name;
                                            forceActiveFocus();
                                            selectAll();
                                        }
                                        // A name that is refused is said why, and the old one stays.
                                        function finish(keep) {
                                            if (done)
                                                return;
                                            done = true;
                                            var name = text.trim();
                                            var old = win.tabs[tabButton.index].name;
                                            if (keep && name.length > 0 && name !== old)
                                                win.keeping(0, 0, function() { win.notice = file.renameSheet(win.tab, name); });
                                            win.renamingTab = -1;
                                            grid.forceActiveFocus();
                                        }
                                        onAccepted: finish(true)
                                        Keys.onEscapePressed: finish(false)
                                        onActiveFocusChanged: if (!activeFocus) finish(true)
                                        // Any click outside the field commits, whatever it lands on,
                                        // and still goes on to what it landed on.
                                        MouseArea {
                                            parent: win.contentItem
                                            anchors.fill: parent
                                            z: 100000
                                            acceptedButtons: Qt.AllButtons
                                            onPressed: function(mouse) {
                                                mouse.accepted = false;
                                                var p = mapToItem(tabEditor, mouse.x, mouse.y);
                                                if (!tabEditor.contains(p))
                                                    tabEditor.finish(true);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        // Tucked in at the right end of the tabs where the bar is
                        // too narrow for them to stand apart.
                        FooterButton { label: "+ Sheet"; quiet: true; visible: footerBar.narrow; onClicked: promptDialog.ask("sheet") }
                        FooterButton { label: "+ Row"; quiet: true; visible: footerBar.narrow; enabled: !win.sheet.isConsts && win.tabs.length > 0; onClicked: win.appendRow() }
                        FooterButton { label: "+ Column"; quiet: true; visible: footerBar.narrow; enabled: !win.sheet.isConsts && win.tabs.length > 0; onClicked: promptDialog.ask("column") }
                        FooterButton { label: "+ Constant"; quiet: true; visible: footerBar.narrow; onClicked: promptDialog.ask("const") }
                    }
                }
                FooterButton {
                    label: "\u203a"
                    quiet: true
                    visible: tabStrip.scrolls
                    enabled: tabStrip.contentX < tabStrip.furthest
                    onClicked: tabStrip.step(1)
                }
                FooterButton { id: addSheetButton; label: "+ Sheet"; quiet: true; visible: !footerBar.narrow; onClicked: promptDialog.ask("sheet") }

                Item { Layout.fillWidth: true }

                FooterButton { id: addRowButton; label: "+ Row"; quiet: true; visible: !footerBar.narrow; enabled: !win.sheet.isConsts && win.tabs.length > 0; onClicked: win.appendRow() }
                FooterButton { id: addColumnButton; label: "+ Column"; quiet: true; visible: !footerBar.narrow; enabled: !win.sheet.isConsts && win.tabs.length > 0; onClicked: promptDialog.ask("column") }
                FooterButton { id: addConstantButton; label: "+ Constant"; quiet: true; visible: !footerBar.narrow; onClicked: promptDialog.ask("const") }
                // Lit while the file defines functions of its own, as `plot` is while it has plots.
                FooterButton { id: fnButton; label: "fn()"; quiet: true; lit: file.revision >= 0 && file.hasCustomFunctions(); tip: "The functions, and the ones this file defines (F1)"; onClicked: functionsDialog.open() }
                FooterButton { id: plotButton; label: "plot"; bars: true; quiet: true; active: win.showPlot; lit: win.plotNames.length > 0; tip: "Show the plots of the file (F7)"; onClicked: win.showPlot = !win.showPlot }
                FooterButton { id: reportButton; label: "report"; glyph: "report"; quiet: true; active: win.showReport; lit: win.hasReport; tip: "Show the report of the file"; onClicked: win.showReport = !win.showReport }
                FooterButton { id: sourceButton; label: "</>"; quiet: true; active: win.showSource; onClicked: win.viewSource(!win.showSource) }
                FooterButton { id: helpButton; label: "?"; quiet: true; onClicked: helpDialog.open() }
            }
        }

        // Below it, a bar of its own for everything the app has to say.
        // The bar above is for what the user presses; this one is for what
        // it answers. In the middle, the message: why a move was refused,
        // how to put down what is being moved, that a formula column is
        // being changed, or what the app has just done or could not do. On
        // the right, what is counted rather than said, and the notes to
        // read. Most of the time there is nothing to say and it is empty.
        Rectangle {
            id: messageBar
            Layout.fillWidth: true
            Layout.preferredHeight: win.fontSize + 10
            color: win.panelColor

            Rectangle { width: parent.width; height: 1; color: win.lineColor }

            // A message that has been said (a refusal, what was just done)
            // fades after a few seconds; resting the mouse on the bar
            // brings it back, and holds it while there. States that are
            // still true (working, moving, a formula column) do not fade.
            HoverHandler {
                id: barHover
                onHoveredChanged: {
                    barMessage.faded = false;
                    if (!hovered)
                        fadeTimer.restart();
                }
            }
            Timer {
                id: fadeTimer
                interval: 5000
                running: barMessage.passing && !barHover.hovered
                onTriggered: {
                    barMessage.faded = barMessage.passing && !barHover.hovered;
                    // What the app said gives way to the column's hint.
                    if (barMessage.faded)
                        barMessage.statusShown = false;
                }
            }

            // What the app has to say, centred in the bar whatever else
            // sits beside it, so it reads as the answer to what was done.
            // Selectable, to be copied word for word, an error to a prompt
            // say: Ctrl+C copies what is selected, or all of it, and Esc
            // goes back to the cells.
            TextEdit {
                id: barMessage
                anchors.centerIn: parent
                width: Math.max(0, Math.min(implicitWidth,
                    parent.width - 2 * barRight.width - 48))
                clip: true
                readOnly: true
                selectByMouse: true
                selectByKeyboard: true
                textFormat: TextEdit.PlainText
                wrapMode: TextEdit.NoWrap
                selectionColor: win.accentColor
                onActiveFocusChanged: if (!activeFocus) deselect()
                Keys.onEscapePressed: grid.forceActiveFocus()
                Keys.onPressed: function(event) {
                    if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_C) {
                        if (selectedText.length === 0)
                            selectAll();
                        copy();
                        event.accepted = true;
                    }
                }
                horizontalAlignment: TextEdit.AlignHCenter
                verticalAlignment: TextEdit.AlignVCenter
                readonly property bool moving: win.grabbedHere
                // Said once, as against a state that holds.
                readonly property bool passing: win.busyText.length === 0 && !win.filterPending
                    && !moving && !win.formulaCell && win.sheet.sampled !== true
                    && (win.notice.length > 0 || file.status.length > 0)
                property bool faded: false
                // Whether a status message still shows, or has given way to the hint.
                property bool statusShown: true
                Connections {
                    target: file
                    function onStatusChanged() { barMessage.statusShown = true; }
                }
                // The column's entry hint is what the bar says when it has nothing
                // else, and it stays.
                readonly property string plotNoteText: win.showPlot ? win.plotNote : ""
                readonly property bool showsEntryHint: (win.entryHint.length > 0 || plotNoteText.length > 0) && win.hint.length === 0 && win.styleWarning.length === 0
                    && win.notice.length === 0 && win.cellWarning.length === 0 && win.cellFull.length === 0
                    && !moving && !win.formulaCell && (file.status.length === 0 || !statusShown) && win.busyText.length === 0 && !win.filterPending
                opacity: faded && win.hint.length === 0 && win.headTip.length === 0 && win.cellWarning.length === 0 && win.styleWarning.length === 0 && !showsEntryHint ? 0 : 1
                Behavior on opacity { NumberAnimation { duration: 700 } }
                onTextChanged: {
                    faded = false;
                    fadeTimer.restart();
                }
                onPassingChanged: faded = false
                // A refusal repeated lights the bar again.
                Connections {
                    target: win
                    function onRefusalRevChanged() {
                        barMessage.faded = false;
                        barMessage.statusShown = true;
                        fadeTimer.restart();
                    }
                }
                text: win.busyText.length > 0 ? win.busyText
                    : win.styleWarning.length > 0 ? win.styleWarning
                    : win.filterPending ? "Filtering\u2026"
                    : win.hint.length > 0 ? win.hint
                    : win.notice.length > 0 ? win.notice
                    : win.headTip.length > 0 ? win.headTip
                    : win.cellWarning.length > 0 ? win.cellWarning
                    : win.cellFull.length > 0 ? win.cellFull
                    : moving ? "Select a " + (win.grabbed.rows ? "row" : "column") + " and paste to move here (Esc cancels)"
                    : win.formulaCell ? "This is a formula column, a change will apply to the entire column"
                    : file.status.length > 0 && (statusShown || win.entryHint.length === 0) ? file.status
                    : win.entryHint.length > 0 ? win.entryHint
                    : plotNoteText.length > 0 ? plotNoteText
                    // With nothing more pressing to say, a calculated sheet
                    // says what it is calculated from.
                    // A formula written over several lines is said in one
                    // here, the bar being one line tall.
                    : win.sheet.view ? win.sheet.name + " := " + win.sheet.view.replace(/\s+/g, " ")
                    : ""
                color: win.styleWarning.length > 0 ? win.warningColor
                    : win.hint.length > 0 ? (win.hintBad ? win.errorColor : win.mutedColor)
                    : win.notice.length > 0 ? win.errorColor
                    : win.headTip.length > 0 ? win.mutedColor
                    : win.cellWarning.length > 0 ? win.warningColor
                    : win.cellFailed ? win.errorColor : win.mutedColor
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.hint.length > 0 ? win.smallSize : win.captionSize
            }

            // Turning while something takes a while: work in hand, or a
            // file being read in the background.
            BusyIndicator {
                anchors.right: barMessage.left
                anchors.rightMargin: 6
                anchors.verticalCenter: parent.verticalCenter
                height: parent.height - 6
                width: height
                padding: 0
                running: win.busyText.length > 0 || file.working || win.filterPending
                visible: running
                Material.accent: win.accentColor
            }

            // On the right, what is counted rather than said: what a
            // selection of several cells adds up to, and the notes to read.
            RowLayout {
                id: barRight
                anchors.right: parent.right
                anchors.rightMargin: 12
                anchors.top: parent.top
                anchors.bottom: parent.bottom
                spacing: 12

                Text {
                    readonly property bool several: !win.sheet.isConsts && win.tabs.length > 0
                        && (win.selTop !== win.selBottom || win.selLeft !== win.selRight)
                    visible: several && !!win.snap
                    Layout.fillHeight: true
                    verticalAlignment: Text.AlignVCenter
                    horizontalAlignment: Text.AlignRight
                    text: win.selSummary
                    color: win.mutedColor
                    elide: Text.ElideRight
                    font.family: win.font.family
                    font.features: win.font.features
                    font.pixelSize: win.captionSize
                }

                // Where the file has money in it, the date its rates are as of;
                // a click fetches the latest.
                FooterButton {
                    visible: file.ratesNote.length > 0 && win.sheetHasMoney
                    implicitHeight: win.fontSize + 6
                    label: file.ratesNote
                    onClicked: file.updateRates()
                }

                FooterButton {
                    readonly property int count: file.notes.length > 0 ? file.notes.split("\n").length : 0
                    visible: count > 0
                    // The bar is one line tall, where the bar above is two.
                    implicitHeight: win.fontSize + 6
                    label: count + (count === 1 ? " note" : " notes")
                    onClicked: notesDialog.open()
                }

                FooterButton {
                    readonly property int count: win.snap.problems.length
                    visible: count > 0
                    implicitHeight: win.fontSize + 6
                    label: count + (count === 1 ? " problem" : " problems")
                    textColor: win.errorColor
                    onClicked: problemsDialog.open()
                }
            }
        }
    }

    // A linked web page, beside the grid where the plots would be.
    Rectangle {
        id: previewPane
        parent: root
        visible: win.showPreview && !win.showSource
        x: root.width - win.reportWidth - win.previewWidth
        y: grid.y - win.notesTopInset
        width: win.previewWidth
        height: grid.height + win.notesTopInset
        color: win.pageColor
        clip: true

        PaneEdge {
            lineAt: 0
            property real startX: 0
            property int startWidth: 0
            onPressed: function(mouse) {
                startX = mapToItem(root, mouse.x, 0).x;
                startWidth = win.previewWidth;
            }
            onPositionChanged: function(mouse) {
                if (pressed)
                    win.plotShare = Math.min(1, Math.max(0.1, (startWidth - (mapToItem(root, mouse.x, 0).x - startX)) / (win.width - win.reportWidth)));
            }
        }

        RowLayout {
            id: previewHeader
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 10
            anchors.rightMargin: 8
            Text {
                Layout.fillWidth: true
                text: win.previewUrl
                textFormat: Text.PlainText
                elide: Text.ElideRight
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            ToolButton {
                text: "Open in browser"
                font.pixelSize: win.smallSize
                onClicked: Qt.openUrlExternally(win.previewUrl)
            }
            ToolButton {
                text: "\u2715"
                font.pixelSize: win.smallSize
                onClicked: {
                    win.previewUrl = "";
                    grid.forceActiveFocus();
                }
            }
        }

        Loader {
            anchors.top: previewHeader.bottom
            anchors.bottom: parent.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 6
            active: win.showPreview
            source: "Preview.qml"
            // A native web view is drawn over everything, so it stands aside
            // while a popup or a dialog is over the pane: not for one, as a
            // tooltip, that is clear of it.
            visible: {
                var over = previewPane.Overlay.overlay;
                if (!over.visible)
                    return true;
                for (var i = 0; i < over.children.length; i++) {
                    var c = over.children[i];
                    if (c.visible && c.x + c.width > previewPane.x && c.x < previewPane.x + previewPane.width && c.y + c.height > previewPane.y)
                        return false;
                }
                return true;
            }
            onLoaded: item.page = Qt.binding(function() { return win.previewUrl; })
            // With no web view to be had, the browser has the page.
            onStatusChanged: {
                if (status === Loader.Error) {
                    Qt.openUrlExternally(win.previewUrl);
                    win.previewUrl = "";
                }
            }
        }
    }

    // The report of the file, at the far right, with a slider of its own, so
    // that it can stand beside the plots. It is the file's, not a sheet's:
    // changing sheet leaves it as it is.
    Rectangle {
        id: reportPane
        parent: root
        // Over the plots and the notes, where it is drawn across them.
        z: 5
        visible: win.showReport && !win.showSource
        x: root.width - win.reportWidth
        y: grid.y - win.notesTopInset
        width: win.reportWidth
        height: grid.height + win.notesTopInset + win.notesInset
        color: win.pageColor
        clip: true

        PaneEdge {
            lineAt: 0
            property real startX: 0
            property int startWidth: 0
            onPressed: function(mouse) {
                startX = mapToItem(root, mouse.x, 0).x;
                startWidth = win.reportWidth;
            }
            onPositionChanged: function(mouse) {
                if (pressed)
                    win.reportShare = Math.min(1, Math.max(0.1, (startWidth - (mapToItem(root, mouse.x, 0).x - startX)) / win.width));
            }
        }

        // Headed as a note is.
        RowLayout {
            id: reportHeader
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.leftMargin: 10
            anchors.rightMargin: 8
            spacing: 2
            Text {
                Layout.fillWidth: true
                text: "Report"
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.captionSize
            }
            // A pencil to write, an eye to see it rendered.
            FooterButton {
                tip: win.reportEdit ? "Preview the report" : "Edit the report as Markdown"
                onClicked: win.reportEdit ? win.finishReport() : win.editReport()
                NoteIcon {
                    anchors.centerIn: parent
                    width: win.fontSize * 1.1
                    height: win.fontSize * 1.1
                    kind: win.reportEdit ? "eye" : "pencil"
                    ink: win.mutedColor
                }
            }
            FooterButton {
                tip: "Close the report"
                onClicked: {
                    win.showReport = false;
                    grid.forceActiveFocus();
                }
                NoteIcon {
                    anchors.centerIn: parent
                    width: win.fontSize * 0.9
                    height: win.fontSize * 0.9
                    kind: "close"
                    ink: win.mutedColor
                }
            }
        }

        // What takes the report elsewhere, at the bottom right.
        Row {
            id: reportFooter
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.rightMargin: 8
            anchors.bottomMargin: 8
            spacing: 6
            PopupButton {
                text: "Save"
                visible: win.hasReport && win.reportError.length === 0
                onClicked: if (win.saveReport()) reportChoice.open()
            }
            PopupButton {
                text: "Open"
                visible: !win.reportEdit && win.reportHtml.length > 0 && win.reportError.length === 0
                onClicked: {
                    var page = file.reportPage();
                    if (page.length > 0)
                        Qt.openUrlExternally(page);
                }
            }
        }

        // The Markdown, being written.
        ScrollView {
            visible: win.reportEdit
            anchors.top: reportHeader.bottom
            anchors.bottom: reportFooter.top
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.margins: 8
            anchors.leftMargin: 10
            TextArea {
                id: reportEditor
                wrapMode: TextEdit.Wrap
                selectByMouse: true
                color: win.textColor
                font.family: win.font.family
                font.pixelSize: win.fontSize
                placeholderText: "Markdown, with {{ values }}"
                background: null
                // Kept on leaving, and still being written: the sheet may be
                // looked at, or changed, meanwhile.
                onActiveFocusChanged: if (!activeFocus) win.saveReport()
                Keys.onPressed: function(event) {
                    var ctrl = event.modifiers & (Qt.ControlModifier | Qt.MetaModifier);
                    if (ctrl && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
                        win.finishReport();
                        event.accepted = true;
                    } else if (event.key === Qt.Key_Escape) {
                        text = file.reportText();
                        win.finishReport();
                        event.accepted = true;
                    }
                }
            }
        }
        // What is wrong with it, or that there is nothing in it yet.
        TextEdit {
            visible: !win.reportEdit && (win.reportHtml.length === 0 || win.reportError.length > 0)
            anchors.top: reportHeader.bottom
            anchors.left: parent.left
            anchors.right: parent.right
            anchors.margins: 12
            readOnly: true
            selectByMouse: true
            wrapMode: TextEdit.Wrap
            textFormat: TextEdit.PlainText
            text: win.reportError.length > 0 ? win.reportError : "No report yet: press the pencil to write one."
            color: win.reportError.length > 0 ? win.errorColor : win.mutedColor
            font.family: win.font.family
            font.pixelSize: win.smallSize
        }
    }

    // The report's web view. A native view is white when it is made, so it is
    // made as soon as the file has a report and kept out of the window, to be
    // moved over the pane once its page is painted.
    Loader {
        id: reportView
        parent: root
        z: 6
        readonly property bool shown: {
            if (!win.showReport || win.showSource || win.reportEdit || win.reportHtml.length === 0
                    || win.reportError.length > 0 || !item || !item.painted)
                return false;
            // It is drawn over everything, so stands aside for a popup.
            var over = reportPane.Overlay.overlay;
            if (!over.visible)
                return true;
            for (var i = 0; i < over.children.length; i++) {
                var c = over.children[i];
                if (c.visible && c.x + c.width > reportPane.x && c.y + c.height > reportPane.y)
                    return false;
            }
            return true;
        }
        x: shown ? reportPane.x + 6 : win.width * 2
        y: reportPane.y + reportHeader.height
        width: Math.max(1, (win.showReport ? win.reportWidth : win.reportShare * win.width) - 6)
        height: Math.max(1, reportPane.height - reportHeader.height - reportFooter.height - 4)
        active: win.showReport || win.hasReport
        source: "Preview.qml"
        onLoaded: item.html = Qt.binding(function() { return win.reportHtml; })
        // With no web view to be had, the browser has the page.
        function fallBack() {
            if (status !== Loader.Error || !win.showReport)
                return;
            var page = file.reportPage();
            if (page.length > 0)
                Qt.openUrlExternally(page);
            win.showReport = false;
        }
        onStatusChanged: fallBack()
        Connections {
            target: win
            function onShowReportChanged() { reportView.fallBack(); }
        }
    }

    // The note of the sheet, at the far left or below the grid, as the plots'
    // settings stand beside the plot or under it. The grid leaves that side
    // to it, and it is laid over that.
    Rectangle {
        id: notesPane
        parent: root
        visible: win.showNotes && !win.showSource
        x: 0
        y: win.notesBelow ? grid.y + grid.height : win.notesAbove ? grid.y - win.notesHeight : grid.y
        width: win.notesBelow || win.notesAbove ? win.notesRight : win.notesWidth
        height: win.notesBelow || win.notesAbove ? win.notesHeight : grid.height
        color: win.pageColor
        clip: true
        Keys.onEscapePressed: grid.forceActiveFocus()
        // Tab from the pane itself, or from words selected in it.
        Keys.onTabPressed: win.focusFirstCard()
        Keys.onBacktabPressed: {
            var stops = win.noteStops();
            if (stops.length > 0) stops[stops.length - 1].forceActiveFocus(Qt.BacktabFocusReason);
        }
        // Over everything, to see a press and then let it through.
        MouseArea {
            anchors.fill: parent
            z: 100
            onPressed: function(mouse) {
                mouse.accepted = false;
                Qt.callLater(win.holdNotes);
            }
        }

        // Where it stands, at the top left: left of the grid, above it or
        // below it, the one in use lit.
        Row {
            id: notesPlaceRow
            x: 8
            y: 4
            Repeater {
                model: ["left", "top", "bottom"]
                FooterButton {
                    id: notesPlaceButton
                    activeFocusOnTab: true
                    Keys.onTabPressed: win.noteTab(notesPlaceButton, 1)
                    Keys.onBacktabPressed: win.noteTab(notesPlaceButton, -1)
                    required property string modelData
                    active: win.notesPlace === modelData
                    tip: "Notes " + (modelData === "left" ? "beside" : modelData === "top" ? "above" : "below") + " the grid"
                    onClicked: win.notesPlace = modelData
                    PlaceGlyph {
                        anchors.centerIn: parent
                        place: notesPlaceButton.modelData
                        ink: notesPlaceButton.active ? win.accentColor : win.mutedColor
                    }
                }
            }
            Item { width: 12; height: 1 }
            // Every heading of the notes folded or opened, and every code block.
            FooterButton {
                id: foldHeadings
                activeFocusOnTab: true
                Keys.onTabPressed: win.noteTab(foldHeadings, 1)
                Keys.onBacktabPressed: win.noteTab(foldHeadings, -1)
                readonly property var keys: win.noteKeys(false)
                readonly property bool shut: win.allFolded(keys)
                tip: "open/close heads"
                HoverHandler { id: foldHeadingsHover }
                ToolTip.visible: foldHeadingsHover.hovered
                ToolTip.text: tip
                ToolTip.delay: 500
                onClicked: win.foldNotes(keys)
                Chevron {
                    anchors.centerIn: parent
                    dir: foldHeadings.shut ? 90 : 180
                    tint: foldHeadings.shut ? win.accentColor : win.mutedColor
                }
            }
            FooterButton {
                id: foldCode
                activeFocusOnTab: true
                Keys.onTabPressed: win.noteTab(foldCode, 1)
                Keys.onBacktabPressed: win.noteTab(foldCode, -1)
                readonly property var keys: win.noteKeys(true)
                readonly property bool shut: win.allFolded(keys)
                tip: "open/close code"
                HoverHandler { id: foldCodeHover }
                ToolTip.visible: foldCodeHover.hovered
                ToolTip.text: tip
                ToolTip.delay: 500
                onClicked: win.foldNotes(keys)
                Text {
                    anchors.centerIn: parent
                    text: "</>"
                    color: foldCode.shut ? win.accentColor : win.mutedColor
                    font.family: win.font.family
                    font.pixelSize: win.noteSize
                    font.bold: true
                }
            }
        }
        Flickable {
            anchors.fill: parent
            anchors.topMargin: notesPlaceRow.y + notesPlaceRow.height + 4
            anchors.leftMargin: 8
            anchors.rightMargin: win.notesBelow || win.notesAbove ? 8 : 11
            anchors.bottomMargin: 8
            contentWidth: width
            contentHeight: notesColumn.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ColumnLayout {
                id: notesColumn
                width: parent.width
                spacing: 8
                Repeater {
                    model: win.noteCardKeys
                    NoteCard {
                        required property string modelData
                        readonly property var entry: win.noteCards.find(function(c) { return win.cardKey(c) === modelData; })
                        Layout.fillWidth: true
                        kind: modelData.split(":")[0]
                        target: modelData.split(":")[1]
                        noteText: entry ? entry.text : ""
                        onKeep: function(t, text) { win.saveNote(t, text, kind); }
                    }
                }
            }
        }
        // The slider: take hold of the edge to change the width, or, below the
        // grid, the height. The pane clips, so the line and the grip are inside it.
        PaneEdge {
            lineAt: win.notesBelow ? 0 : win.notesAbove ? 6 : 6
            flat: win.notesBelow || win.notesAbove
            x: win.notesBelow || win.notesAbove ? 0 : parent.width - 9
            y: win.notesAbove ? parent.height - 9 : 0
            property real startAt: 0
            property real startSize: 0
            onPressed: function(mouse) {
                var at = mapToItem(root, mouse.x, mouse.y);
                startAt = win.notesBelow || win.notesAbove ? at.y : at.x;
                startSize = win.notesBelow || win.notesAbove ? win.notesHeight : win.notesWidth;
            }
            onPositionChanged: function(mouse) {
                if (!pressed) return;
                var at = mapToItem(root, mouse.x, mouse.y);
                var size = win.notesBelow ? startSize - (at.y - startAt)
                    : win.notesAbove ? startSize + at.y - startAt : startSize + at.x - startAt;
                // Pushed right in, it closes, and opens at its usual size.
                if (size < win.fontSize * 5) {
                    win.showNotes = false;
                    win.notesPref = 0;
                    win.notesTall = 0;
                } else if (win.notesBelow || win.notesAbove) {
                    win.notesTall = size;
                } else {
                    win.notesPref = size;
                }
            }
        }
    }

    // The plots of the file, beside the grid. The grid leaves its right side
    // to it, and it is laid over that.
    Rectangle {
        id: plotPane
        parent: root
        visible: win.showPlot && !win.showSource
        x: root.width - win.reportWidth - win.plotTotalWidth
        y: grid.y - win.notesTopInset
        width: win.plotPaneWidth
        height: grid.height + win.notesInset + win.notesTopInset - win.plotSettingsHeight
        color: win.pageColor
        clip: true
        onWidthChanged: plotTimer.restart()
        onHeightChanged: plotTimer.restart()

        PaneEdge {
            // The pane clips, so the line and the grip are inside it.
            lineAt: 0
            property real startX: 0
            property int startWidth: 0
            onPressed: function(mouse) {
                startX = mapToItem(root, mouse.x, 0).x;
                startWidth = win.plotTotalWidth;
            }
            onPositionChanged: function(mouse) {
                if (pressed)
                    win.plotShare = Math.min(1, Math.max(0.1, (startWidth - (mapToItem(root, mouse.x, 0).x - startX)) / (win.width - win.reportWidth)));
            }
        }

        // A pencil to see the source, an eye to see it drawn, as the report has.
        FooterButton {
            id: plotSourceButton
            visible: plotView.drawn
            anchors.right: gearButton.left
            anchors.verticalCenter: gearButton.verticalCenter
            tip: win.plotSource ? "Show the plot" : "See the plot's SVG source"
            onClicked: win.plotSource = !win.plotSource
            NoteIcon {
                anchors.centerIn: parent
                width: win.fontSize * 1.1
                height: win.fontSize * 1.1
                kind: win.plotSource ? "eye" : "pencil"
                ink: win.mutedColor
            }
        }

        // Which plot, and what it is made of: a button for each plot, then
        // for each control. Each opens what changes it.
        // The settings, at the top right.
        Rectangle {
            id: gearButton
            x: parent.width - width - 8
            y: 6
            width: win.fontSize * 2
            height: win.fontSize * 2
            radius: 4
            color: win.showPlotSettings ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
                : gearArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08) : "transparent"
            GearIcon {
                anchors.centerIn: parent
                width: parent.width - 8
                height: parent.height - 8
                ink: win.showPlotSettings ? win.accentColor : win.mutedColor
            }
            MouseArea {
                id: gearArea
                anchors.fill: parent
                hoverEnabled: true
                cursorShape: Qt.PointingHandCursor
                onClicked: win.showPlotSettings = !win.showPlotSettings
                onContainsMouseChanged: win.hover(gearButton, containsMouse ? "The settings of the plot" : "", false)
            }
        }

        // The focus of the tabs: Left and Right choose the plot, Enter opens its
        // settings, N makes a plot, and Esc puts the plots away.
        Item {
            id: plotNav
            width: 1
            height: 1
            activeFocusOnTab: plotPane.visible || activeFocus
            // Past the last plot is `+ Plot`: the arrows go on to it, and Enter makes a plot.
            property bool onAdd: false
            Keys.onPressed: function(event) {
                var n = win.plotNames.length;
                var back = event.key === Qt.Key_Left || event.key === Qt.Key_Up;
                var forward = event.key === Qt.Key_Right || event.key === Qt.Key_Down;
                if (back || forward) {
                    // The stops are the plots, then `+ Plot` where it is enabled.
                    var stops = n + (addButton.enabled ? 1 : 0);
                    if (stops > 0) {
                        var at = onAdd ? n : win.plotIndex;
                        at = (at + (forward ? 1 : stops - 1)) % stops;
                        onAdd = at >= n;
                        if (!onAdd) win.plotIndex = at;
                    }
                } else if (event.key === Qt.Key_Home) {
                    onAdd = false;
                    if (n > 0) win.plotIndex = 0;
                } else if (event.key === Qt.Key_End) {
                    onAdd = addButton.enabled;
                    if (!onAdd && n > 0) win.plotIndex = n - 1;
                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter || event.key === Qt.Key_Space) {
                    if (onAdd) {
                        onAdd = false;
                        win.newPlot();
                    } else {
                        if (!win.showPlotSettings) win.showPlotSettings = true;
                        Qt.callLater(win.focusSettings);
                    }
                } else if (event.key === Qt.Key_N || event.key === Qt.Key_Plus) {
                    onAdd = false;
                    win.newPlot();
                } else if (event.key === Qt.Key_Escape) {
                    win.showPlot = false;
                    grid.forceActiveFocus();
                } else {
                    return;
                }
                win.plotProblem = "";
                event.accepted = true;
            }
        }

        Column {
            id: plotHeader
            x: 8
            y: 6
            width: parent.width - 16 - gearButton.width - (plotSourceButton.visible ? plotSourceButton.width : 0)
            spacing: 4
            onHeightChanged: plotTimer.restart()

            Flow {
                id: plotTabs
                width: parent.width
                spacing: 2
                Repeater {
                    model: win.plotNames
                    FooterButton {
                        required property int index
                        required property string modelData
                        label: modelData
                        active: index === win.plotIndex
                        onClicked: {
                            win.plotProblem = "";
                            win.plotIndex = index;
                            plotNav.forceActiveFocus();
                        }
                        onDoubleClicked: {
                            win.plotIndex = index;
                            promptDialog.ask("renamePlot");
                        }
                        // Where the keys are: a frame round the plot chosen.
                        Rectangle {
                            anchors.fill: parent
                            radius: 4
                            color: "transparent"
                            border.width: 2
                            border.color: win.accentColor
                            visible: plotNav.activeFocus && parent.active && !plotNav.onAdd
                        }
                    }
                }
                // A new plot, to the right of the tabs: it is made of the sheet shown, as
                // a line, and the settings open to say the rest.
                FooterButton {
                    id: addButton
                    label: "+ Plot"
                    quiet: true
                    enabled: win.snap.sheets.length > 0 && !win.sheet.isConsts
                    onClicked: win.newPlot()
                    Rectangle {
                        anchors.fill: parent
                        radius: 4
                        color: "transparent"
                        border.width: 2
                        border.color: win.accentColor
                        visible: plotNav.activeFocus && plotNav.onAdd
                    }
                }
            }
        }

        // The drawing, held in two: a new one is read into the one out of
        // sight, and fades in over the old when it is ready, so that nothing
        // blanks as the pane changes.
        Item {
            id: plotView
            readonly property bool drawn: win.plotNames.length > 0 && win.plotSvg.indexOf("<svg") === 0
            visible: win.plotSvg.indexOf("<svg") === 0 && !win.plotSource
            y: plotHeader.y + plotHeader.height + 8
            width: parent.width
            // The buttons under it have their room kept.
            height: Math.max(0, parent.height - y - plotFooter.height - 12)
            property var front: null
            property var coming: null
            function show() {
                if (win.plotSvg.indexOf("<svg") !== 0)
                    return;
                plotFade.complete();
                var next = front === plotShotA ? plotShotB : plotShotA;
                coming = null;
                next.opacity = 0;
                next.source = "";
                next.drawW = win.plotDrawW;
                next.drawH = win.plotDrawH;
                next.plot = win.plotNames[win.plotIndex] || "";
                coming = next;
                next.source = "data:image/svg+xml;utf8," + encodeURIComponent(win.plotSvg);
                arrive();
            }
            function arrive() {
                if (coming === null || coming.status !== Image.Ready)
                    return;
                var older = front;
                front = coming;
                coming = null;
                front.z = 1;
                if (older !== null)
                    older.z = 0;
                plotFade.older = older;
                plotFade.target = front;
                plotFade.restart();
            }
            Connections {
                target: win
                function onPlotSvgChanged() { plotView.show(); }
            }
            NumberAnimation {
                id: plotFade
                property var older: null
                property: "opacity"
                from: 0
                to: 1
                duration: 180
                onFinished: if (older !== null) older.opacity = 0
            }
            PlotShot { id: plotShotA; onStatusChanged: plotView.arrive() }
            PlotShot { id: plotShotB; onStatusChanged: plotView.arrive() }

            // Zoom and pan controls for a contour plot, over its top right
            // corner; the wheel, a drag and a double click do the same.
            Rectangle {
                id: viewControls
                z: 3
                visible: plotMarks.contour
                anchors.top: parent.top
                anchors.right: parent.right
                anchors.topMargin: 4
                anchors.rightMargin: 16
                width: controlColumn.width + 8
                height: controlColumn.height + 8
                radius: 4
                color: win.panelColor
                opacity: 0.92
                function redraw() {
                    if (!viewTimer.running)
                        viewTimer.start();
                }
                Column {
                    id: controlColumn
                    x: 4
                    y: 4
                    spacing: 2
                    Row {
                        spacing: 4
                        Slider {
                            id: zoomSlider
                            width: Math.round(win.fontSize * 9)
                            height: Math.round(win.fontSize * 1.6)
                            from: 0
                            to: 12
                            stepSize: 0.05
                            value: win.plotZoomLevel
                            onMoved: {
                                var name = win.plotNames[win.plotIndex];
                                file.plotZoomMiddle(name, Math.pow(2, value) / file.plotZoomOf(name));
                                viewControls.redraw();
                            }
                        }
                        StyleButton {
                            label: "Fit"
                            tip: "Whole plot"
                            wide: true
                            onPressed: { file.plotResetView(win.plotNames[win.plotIndex]); win.drawPlot(); }
                        }
                    }
                }
            }

            // A click on a mark lights up the row it stands for. On a contour
            // plot the wheel zooms about the pointer, a drag moves it, and a
            // double click shows it whole again.
            Timer { id: viewTimer; interval: 40; onTriggered: win.drawPlot() }
            MouseArea {
                id: plotMarks
                z: 2
                x: 12
                width: plotView.front ? plotView.front.imageWidth : 0
                height: plotView.front ? plotView.front.imageHeight : 0
                readonly property bool contour: win.plotInfo.controls.type === "contour"
                property real startX: 0
                property real startY: 0
                property real lastX: 0
                property real lastY: 0
                property bool moved: false
                cursorShape: contour && pressed && moved ? Qt.ClosedHandCursor : Qt.PointingHandCursor
                // The drawing's pixels for the pointer's, or null where it is not on one.
                function drawn(mx, my) {
                    var shot = plotView.front;
                    if (!shot || shot.paintedWidth <= 0 || win.plotNames[win.plotIndex] !== shot.plot)
                        return null;
                    return { shot: shot,
                             u: (mx - (width - shot.paintedWidth) / 2) / shot.paintedWidth * shot.drawW,
                             v: my / shot.paintedHeight * shot.drawH };
                }
                onPressed: function(mouse) {
                    startX = lastX = mouse.x;
                    startY = lastY = mouse.y;
                    moved = false;
                }
                onPositionChanged: function(mouse) {
                    if (!contour || !pressed)
                        return;
                    if (!moved && Math.hypot(mouse.x - startX, mouse.y - startY) < 4)
                        return;
                    var at = drawn(mouse.x, mouse.y);
                    if (at === null)
                        return;
                    moved = true;
                    var k = at.shot.drawW / at.shot.paintedWidth;
                    file.plotDrag(at.shot.plot, (mouse.x - lastX) * k, (mouse.y - lastY) * k);
                    lastX = mouse.x;
                    lastY = mouse.y;
                    if (!viewTimer.running)
                        viewTimer.start();
                }
                onWheel: function(wheel) {
                    var at = contour ? drawn(wheel.x, wheel.y) : null;
                    if (at === null) {
                        wheel.accepted = false;
                        return;
                    }
                    var titled = String(win.plotInfo.controls.title || "").length > 0;
                    file.plotZoom(at.shot.plot, Math.pow(1.0015, wheel.angleDelta.y), at.u, at.v,
                                  at.shot.drawW, at.shot.drawH, titled);
                    if (!viewTimer.running)
                        viewTimer.start();
                }
                onDoubleClicked: function(mouse) {
                    var at = contour ? drawn(mouse.x, mouse.y) : null;
                    if (at === null)
                        return;
                    file.plotResetView(at.shot.plot);
                    viewTimer.start();
                }
                onClicked: function(mouse) {
                    if (moved)
                        return;
                    var shot = plotView.front;
                    if (shot.paintedWidth <= 0 || win.plotNames[win.plotIndex] !== shot.plot)
                        return;
                    var u = (mouse.x - (width - shot.paintedWidth) / 2) / shot.paintedWidth * shot.drawW;
                    var v = mouse.y / shot.paintedHeight * shot.drawH;
                    var found = file.plotCellAt(shot.plot, shot.drawW, shot.drawH, u, v);
                    if (found.length === 0)
                        return;
                    var at = JSON.parse(found);
                    if (at.sheet !== win.sheet.name)
                        return;
                    // The row lights up; of a heatmap, the cell.
                    if (win.plotInfo.controls.type === "heatmap")
                        win.selectCell(at.row, at.col, false);
                    else
                        win.selectLine(true, at.row, false);
                    grid.forceActiveFocus();
                }
            }
        }

        // The SVG, to be read and copied from.
        ScrollView {
            visible: win.plotSource && plotView.drawn
            x: 8
            y: plotView.y
            width: parent.width - 16
            height: plotView.height
            clip: true
            TextArea {
                readOnly: true
                selectByMouse: true
                // A tag to a line.
                // Asked again whenever the plot is drawn again.
                text: parent.visible && win.plotSvg.length > 0 ? file.plotSource(win.plotNames[win.plotIndex], win.plotDrawW, win.plotDrawH).replace(/></g, ">\n<") : ""
                wrapMode: TextEdit.Wrap
                color: win.textColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
                background: null
            }
        }

        // What takes the plot elsewhere, at the bottom right.
        Row {
            id: plotFooter
            visible: plotView.drawn
            anchors.right: parent.right
            anchors.bottom: parent.bottom
            anchors.rightMargin: 8
            anchors.bottomMargin: 8
            spacing: 6
            PopupButton {
                text: "Save"
                onClicked: plotDialog.ask()
            }
            PopupButton {
                text: "Open"
                onClicked: {
                    var page = file.plotPage(win.plotNames[win.plotIndex], win.plotDrawW, win.plotDrawH);
                    if (page.length > 0)
                        Qt.openUrlExternally(page);
                }
            }
        }

        // Nothing to draw: there is none, or it could not be.
        Text {
            // Not while the first drawing is still to come.
            visible: win.plotNames.length === 0 || (win.plotSvg.length > 0 && win.plotSvg.indexOf("<svg") !== 0)
            x: 16
            y: plotHeader.y + plotHeader.height + 12
            width: parent.width - 32
            wrapMode: Text.Wrap
            color: win.mutedColor
            font.family: win.font.family
            font.pixelSize: win.smallSize
            text: win.plotNames.length > 0 ? "This plot cannot be drawn: see the bar below."
                : win.sheet.isConsts ? "The constants have no plots. Go to a sheet to see or make its plots."
                : win.plotAllNames.length > 0 ? "No plot reads this sheet. Press + Plot to make one."
                : "This file has no plots yet. Press + Plot to make one."
        }
    }

    // The settings of the plot the pane is on, in a pane of their own to the
    // right of it: the kind as a tile of pictures, the data, the columns as
    // chips to tick, the title and the size.
    Rectangle {
        id: plotSettings
        parent: root
        visible: win.showPlot && win.showPlotSettings && !win.showSource
        focus: false
        // Esc puts the settings away and leaves the focus on the plots' tabs;
        // F2 renames the plot.
        Keys.onEscapePressed: function(event) {
            win.showPlotSettings = false;
            plotNav.forceActiveFocus();
            event.accepted = true;
        }
        Keys.onTabPressed: function(event) {
            win.settingsStep(1);
            event.accepted = true;
        }
        Keys.onBacktabPressed: function(event) {
            win.settingsStep(-1);
            event.accepted = true;
        }
        Keys.onPressed: function(event) {
            if (event.key === Qt.Key_F2 && win.plotNames.length > 0) {
                promptDialog.ask("renamePlot");
                event.accepted = true;
            } else if (event.key === Qt.Key_Left || event.key === Qt.Key_Right
                    || event.key === Qt.Key_Up || event.key === Qt.Key_Down) {
                // A text field's arrows are its own.
                var f = win.activeFocusItem;
                if (f && f.cursorPosition !== undefined)
                    return;
                win.settingsArrow(event.key);
                event.accepted = true;
            }
        }
        x: root.width - win.reportWidth - width
        y: grid.y + grid.height + win.notesInset - height
        width: win.plotSettingsBelow ? win.plotTotalWidth : win.plotSettingsWidth
        height: win.plotSettingsBelow ? win.plotSettingsHeight : grid.height + win.notesInset + win.notesTopInset
        color: win.pageColor

        // The edge: take hold of it to change the width of the settings, or,
        // under the plot, of the plot and its settings together.
        PaneEdge {
            property real startX: 0
            property real startWidth: 0
            onPressed: function(mouse) {
                startX = mapToItem(root, mouse.x, 0).x;
                startWidth = parent.width;
            }
            onPositionChanged: function(mouse) {
                if (!pressed)
                    return;
                var wide = startWidth - (mapToItem(root, mouse.x, 0).x - startX);
                if (win.plotSettingsBelow)
                    win.plotShare = Math.min(1, Math.max(0.1, wide / (win.width - win.reportWidth)));
                else
                    win.plotSettingsPref = wide;
            }
        }
        // Under the plot, the edge between them: their heights.
        PaneEdge {
            visible: win.plotSettingsBelow
            flat: true
            property real startY: 0
            property real startHeight: 0
            onPressed: function(mouse) {
                startY = mapToItem(root, 0, mouse.y).y;
                startHeight = win.plotSettingsHeight;
            }
            onPositionChanged: function(mouse) {
                if (pressed)
                    win.plotSettingsTall = startHeight - (mapToItem(root, 0, mouse.y).y - startY);
            }
        }

        Text {
            visible: win.plotNames.length === 0
            x: 16
            y: 16
            width: parent.width - 32
            wrapMode: Text.Wrap
            color: win.mutedColor
            font.family: win.font.family
            font.pixelSize: win.smallSize
            text: "Settings appear here for the plot you choose."
        }

        // Where the settings stand, shown whether or not there is a plot: kept for the
        // session, not for a file.
        Row {
            id: placeButtons
            x: parent.width - width - 14
            y: win.plotSettingsBelow ? 20 : 14
            z: 3
            Repeater {
                model: [false, true]
                FooterButton {
                    id: placeButton
                    required property bool modelData
                    property bool navStop: true
                    active: win.plotSettingsBelow === modelData
                    tip: modelData ? "Settings under the plot" : "Settings beside the plot"
                    onClicked: win.plotSettingsBelow = modelData
                    PlaceGlyph {
                        anchors.centerIn: parent
                        below: placeButton.modelData
                        ink: placeButton.active ? win.accentColor : win.mutedColor
                    }
                }
            }
        }

        Flickable {
            id: settingsFlick
            visible: win.plotNames.length > 0
            anchors.fill: parent
            anchors.leftMargin: 1
            anchors.topMargin: win.plotSettingsBelow ? 6 : 0
            contentHeight: settingsColumn.height + 28
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}

            Column {
                id: settingsColumn
                x: 14
                y: 14
                width: settingsFlick.width - 28
                spacing: 16

                // Its name, and what it reads.
                Item {
                    width: parent.width
                    height: nameColumn.height
                    Column {
                        id: nameColumn
                        width: parent.width - placeButtons.width - 4
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: win.textColor
                            font.family: win.font.family
                            font.pixelSize: win.fontSize + 3
                            font.weight: Font.DemiBold
                            text: win.plotNames[win.plotIndex] || ""
                            MouseArea {
                                anchors.fill: parent
                                onDoubleClicked: promptDialog.ask("renamePlot")
                                onContainsMouseChanged: win.hover(this, containsMouse ? "Double-click to rename the plot" : "", false)
                            }
                        }
                        Text {
                            width: parent.width
                            elide: Text.ElideRight
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                            text: {
                                var at = win.plotAllNames.indexOf(win.plotNames[win.plotIndex]);
                                return at >= 0 && win.plotParents[at] ? "reads " + win.plotParents[at] : "";
                            }
                        }
                    }
                }

                // The kind.
                Column {
                    width: parent.width
                    spacing: 6
                    SettingsLabel { text: "Type" }
                    Flickable {
                        id: tilesFlick
                        width: parent.width
                        // Always as at the default width of the pane, so that the tiles keep
                        // their size as it is dragged: they wrap to more or fewer to a row.
                        readonly property real tile: Math.floor((Math.round(win.fontSize * 22) - 1 - 28 - 10 - 12) / 3)
                        readonly property int perRow: Math.max(1, Math.floor((width - 10 + 6) / (tile + 6)))
                        readonly property real tileH: tile * 0.82
                        // A row and a third, so that there is more to find, until
                        // dragged to another height by the grip below.
                        height: win.kindTilesPref > 0
                            ? Math.max(tileH * 0.6, Math.min(win.kindTilesPref, kindTiles.height))
                            : Math.min(tileH * 1.3 + 2, kindTiles.height)
                        contentHeight: kindTiles.height
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AlwaysOn; width: 8 }
                        // Bring the plot's own kind into view.
                        function showCurrent() {
                            var at = win.plotKinds.indexOf(win.plotInfo.controls.type || "");
                            if (at < 0 || tileH <= 0)
                                return;
                            var top = Math.floor(at / perRow) * (tileH + 6);
                            if (top < contentY)
                                contentY = top;
                            else if (top + tileH > contentY + height)
                                contentY = Math.min(top, contentHeight - height);
                        }
                        Connections {
                            target: win
                            function onPlotInfoChanged() { tilesFlick.showCurrent(); }
                        }
                        Flow {
                            id: kindTiles
                            width: tilesFlick.width - 10
                            spacing: 6
                            Repeater {
                                model: win.plotKinds
                                Rectangle {
                                    id: tileBox
                                    required property string modelData
                                    readonly property bool on: (win.plotInfo.controls.type || "") === modelData
                                    // Why the data does not suit this kind, if it does not.
                                    readonly property string why: (win.plotInfo.fit && win.plotInfo.fit[modelData]) || ""
                                    width: tilesFlick.tile
                                    height: tilesFlick.tileH
                                    radius: 8
                                    opacity: why.length > 0 ? 0.35 : 1
                                    color: on ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.2)
                                        : tileArea.containsMouse && why.length === 0 ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.09) : win.panelColor
                                    border.width: on || activeFocus ? 2 : 1
                                    border.color: on || activeFocus ? win.accentColor : win.lineColor
                                    property bool navStop: why.length === 0
                                    Keys.onPressed: function(event) {
                                        if (why.length === 0 && (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
                                            win.setPlot("type", modelData);
                                            event.accepted = true;
                                        }
                                    }
                                    // Kept in view as the tab key goes down the tiles.
                                    onActiveFocusChanged: if (activeFocus) {
                                        if (y < tilesFlick.contentY) tilesFlick.contentY = y;
                                        else if (y + height > tilesFlick.contentY + tilesFlick.height) tilesFlick.contentY = y + height - tilesFlick.height;
                                    }
                                    Behavior on color { ColorAnimation { duration: 120 } }
                                    KindIcon {
                                        anchors.horizontalCenter: parent.horizontalCenter
                                        y: 7
                                        width: parent.width - 20
                                        height: parent.height - 28
                                        kind: tileBox.modelData
                                        ink: tileBox.on ? win.accentColor : win.textColor
                                    }
                                    Text {
                                        anchors.horizontalCenter: parent.horizontalCenter
                                        anchors.bottom: parent.bottom
                                        anchors.bottomMargin: 5
                                        color: tileBox.on ? win.accentColor : win.mutedColor
                                        font.family: win.font.family
                                        font.pixelSize: win.smallSize - 1
                                        text: tileBox.modelData
                                    }
                                    MouseArea {
                                        id: tileArea
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        cursorShape: tileBox.why.length > 0 ? Qt.ArrowCursor : Qt.PointingHandCursor
                                        onClicked: if (tileBox.why.length === 0) win.setPlot("type", tileBox.modelData)
                                        // A kind the data does not suit says why in the bar below.
                                        onContainsMouseChanged: win.hover(tileBox, containsMouse && tileBox.why.length > 0 ? tileBox.modelData + ": " + tileBox.why : "", true)
                                    }
                                }
                            }
                        }
                    }
                    // A grip under the tiles: drag it to show more or fewer.
                    Item {
                        width: parent.width
                        height: 10
                        Rectangle {
                            anchors.centerIn: parent
                            width: 36
                            height: 3
                            radius: 2
                            color: gripArea.containsMouse || gripArea.pressed ? win.accentColor : win.lineColor
                        }
                        MouseArea {
                            id: gripArea
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.SplitVCursor
                            property real startY: 0
                            property real startHeight: 0
                            onPressed: function(mouse) {
                                startY = mapToItem(settingsColumn, mouse.x, mouse.y).y;
                                startHeight = tilesFlick.height;
                            }
                            onPositionChanged: function(mouse) {
                                if (pressed)
                                    win.kindTilesPref = Math.max(1, startHeight + mapToItem(settingsColumn, mouse.x, mouse.y).y - startY);
                            }
                        }
                    }
                }

                // Where the values come from.
                Column {
                    width: parent.width
                    spacing: 6
                    SettingsLabel { text: "Data" }
                    SettingsText {
                        value: win.plotInfo.controls.data || ""
                        placeholderText: "a sheet or expression"
                        onCommitted: function(value) { win.setPlot("data", value) }
                    }
                }

                // A title.
                Column {
                    width: parent.width
                    spacing: 6
                    SettingsLabel { text: "Title" }
                    SettingsField {
                        width: parent.width
                        text: win.plotInfo.controls.title || ""
                        placeholderText: ""
                        onCommitted: function(value) { win.setPlot("title", value) }
                    }
                }

                // The columns: one for the labels, any number for the values.
                // Only what the kind of plot takes, and only the columns that
                // suit each: values must be numbers, and a scatter or bubble
                // plot's labels too.
                Column {
                    id: axes
                    width: parent.width
                    spacing: 6
                    readonly property string kind: win.plotInfo.controls.type || ""
                    readonly property bool onAxes: ["line", "bar", "candle", "scatter", "area", "stacked", "step", "waterfall", "bubble"].indexOf(kind) >= 0
                    readonly property bool showX: kind !== "histogram" && kind !== "box"
                    readonly property bool xNumeric: kind === "scatter" || kind === "bubble"
                    readonly property var numeric: win.plotInfo.numeric || []
                    // A contour's `x`, left unsaid, is the first column of points.
                    readonly property string xName: win.plotInfo.controls.x
                        || (kind === "contour" ? (win.plotInfo.pointCols || [])[0] : win.plotInfo.columns[0]) || ""
                    readonly property var others: win.plotInfo.columns.filter(function(c) { return c !== xName; })
                    // The columns offered, kept as they are unless they change, so
                    // that ticking a control does not make the chips again.
                    property var xChoices: []
                    property var candidates: []
                    function sync() {
                        var cols = win.plotInfo.columns || [];
                        // Only a column that leaves another of numbers for the values.
                        var x = cols.filter(function(c) {
                            // A number is not offered as a contour's points.
                            if ((win.plotInfo.controls.type || "") === "contour")
                                return numeric.indexOf(c) < 0;
                            if (xNumeric && numeric.indexOf(c) < 0) return false;
                            return numeric.some(function(n) { return n !== c; });
                        });
                        var y = others.filter(function(c) { return numeric.indexOf(c) >= 0; });
                        if (JSON.stringify(x) !== JSON.stringify(xChoices)) xChoices = x;
                        if (JSON.stringify(y) !== JSON.stringify(candidates)) candidates = y;
                    }
                    Component.onCompleted: sync()
                    Connections {
                        target: win
                        function onPlotInfoChanged() { axes.sync(); }
                    }
                    readonly property var given: (win.plotInfo.controls.y || "").split(",").map(function(c) { return c.trim(); }).filter(function(c) { return c.length > 0; })
                    readonly property var current: given.length > 0 ? given : candidates
                    // The columns on the axis on the right, of those drawn.
                    readonly property var y2Cols: (win.plotInfo.controls.y2 || "").split(",").map(function(c) { return c.trim(); }).filter(function(c) { return c.length > 0; })
                    readonly property bool y2Ok: ["line", "step", "scatter", "bar", "area", "hbar"].indexOf(kind) >= 0
                    readonly property bool logXOk: ["line", "step", "area", "scatter", "bubble"].indexOf(kind) >= 0 && numeric.indexOf(xName) >= 0
                    readonly property bool logYOk: ["line", "step", "scatter", "bubble"].indexOf(kind) >= 0
                    readonly property bool fitOk: ["line", "step", "area", "scatter", "bubble"].indexOf(kind) >= 0
                    readonly property var colorCols: win.plotInfo.colorCols || []
                    readonly property bool colorOk: colorCols.length > 0
                        && ["scatter", "bubble", "bar", "hbar", "pie", "donut"].indexOf(kind) >= 0
                    readonly property bool originInX: !!(win.plotInfo.originIn && win.plotInfo.originIn.x)
                    readonly property bool originInY: !!(win.plotInfo.originIn && win.plotInfo.originIn.y)
                    // Where there is a unit to show: in the column of x, or in a column of y.
                    readonly property var unitCols: win.plotInfo.unitCols || []
                    readonly property bool xHasUnit: unitCols.indexOf(xName) >= 0
                    readonly property bool yHasUnit: current.some(function(c) { return unitCols.indexOf(c) >= 0; })
                    readonly property bool cartesian: onAxes || kind === "hbar" || kind === "hstacked" || kind === "histogram" || kind === "box"
                    readonly property bool labelsOk: onAxes || kind === "hbar" || kind === "hstacked" || kind === "histogram"
                    SettingsLabel {
                        visible: axes.showX
                        text: axes.onAxes ? "X-axis" : axes.kind === "heatmap" ? "Rows" : axes.kind === "contour" ? "Points" : "Labels"
                    }
                    Flow {
                        visible: axes.showX
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: axes.xChoices
                            SettingsChip {
                                required property string modelData
                                text: modelData
                                on: modelData === axes.xName
                                onClicked: win.setPlot("x", axes.kind !== "contour" && modelData === win.plotInfo.columns[0] ? "" : modelData)
                            }
                        }
                    }
                    Flow {
                        width: parent.width
                        spacing: 6
                        SettingsCheck {
                            visible: axes.showX && axes.onAxes && axes.numeric.indexOf(axes.xName) >= 0 && (axes.xHasUnit || on)
                            flag: "units"
                            axis: "x"
                            text: "Units"
                        }
                        SettingsCheck {
                            visible: axes.showX && axes.onAxes
                            flag: "ticks"
                            axis: "x"
                            text: "Ticks"
                        }
                        SettingsCheck {
                            visible: axes.showX && axes.logXOk
                            flag: "logx"
                            text: "Log"
                        }
                        SettingsCheck {
                            // Not offered where the origin is in view already, unless it is on.
                            visible: axes.showX && axes.onAxes && axes.numeric.indexOf(axes.xName) >= 0 && (!axes.originInX || on)
                            flag: "origin"
                            axis: "x"
                            text: "Origin"
                        }
                    }
                    SettingsLabel {
                        text: axes.onAxes ? "Y-axis" : axes.kind === "heatmap" ? "Columns" : axes.kind === "contour" ? "Value" : "Values"
                    }
                    Flow {
                        width: parent.width
                        spacing: 6
                        // A contour's points with altitudes are a value too,
                        // the one taken where `y` is left unsaid.
                        SettingsChip {
                            visible: axes.kind === "contour" && text.length > 0
                            text: win.plotInfo.altitude || ""
                            on: axes.given.length === 0
                            onClicked: win.setPlot("y", "")
                        }
                        Repeater {
                            model: axes.candidates
                            SettingsChip {
                                required property string modelData
                                text: modelData
                                on: axes.kind === "contour" ? modelData === (axes.given[0] || "") : axes.current.indexOf(modelData) >= 0
                                onClicked: {
                                    // One column; none chosen is the altitude.
                                    if (axes.kind === "contour") {
                                        win.setPlot("y", modelData);
                                        return;
                                    }
                                    var next = axes.candidates.filter(function(c) {
                                        return c === modelData ? axes.current.indexOf(c) < 0 : axes.current.indexOf(c) >= 0;
                                    });
                                    if (next.length === 0)
                                        return;
                                    // A column taken off is taken off the right axis too.
                                    var kept = axes.y2Cols.filter(function(c) { return next.indexOf(c) >= 0; });
                                    if (kept.length !== axes.y2Cols.length)
                                        win.setPlot("y2", kept.length === next.length ? "" : kept.join(", "));
                                    // All of them is left unsaid, unless there are columns of text
                                    // that the plot would then take for values.
                                    win.setPlot("y", next.length === axes.others.length ? "" : next.join(", "));
                                }
                            }
                        }
                    }
                    Flow {
                        width: parent.width
                        spacing: 6
                        SettingsCheck {
                            visible: axes.cartesian && (axes.yHasUnit || on)
                            flag: "units"
                            axis: "y"
                            text: "Units"
                        }
                        SettingsCheck {
                            visible: axes.cartesian
                            flag: "ticks"
                            axis: "y"
                            text: "Ticks"
                        }
                        SettingsCheck {
                            visible: axes.logYOk
                            flag: "logy"
                            text: "Log"
                        }
                        SettingsCheck {
                            visible: axes.cartesian && (!axes.originInY || on)
                            flag: "origin"
                            axis: "y"
                            text: "Origin"
                        }
                    }
                    // An axis of its own on the right, for some of the columns: there
                    // is a choice only once two or more are drawn, and one stays on
                    // the left.
                    SettingsLabel {
                        visible: axes.y2Ok
                        text: axes.kind === "hbar" ? "X′-axis (top)" : "Y′-axis (right)"
                        opacity: axes.current.length > 1 ? 1 : 0.45
                    }
                    Flow {
                        visible: axes.y2Ok
                        enabled: axes.current.length > 1
                        opacity: enabled ? 1 : 0.45
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: axes.current
                            SettingsChip {
                                required property string modelData
                                text: modelData
                                on: axes.y2Cols.indexOf(modelData) >= 0
                                onClicked: {
                                    var next = axes.current.filter(function(c) {
                                        return c === modelData ? !on : axes.y2Cols.indexOf(c) >= 0;
                                    });
                                    if (next.length === axes.current.length)
                                        return;
                                    win.setPlot("y2", next.join(", "));
                                }
                            }
                        }
                    }
                    SettingsLabel {
                        visible: axes.fitOk
                        text: "Curve fit"
                    }
                    Flow {
                        visible: axes.fitOk
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: ["none", "polyline", "straight", "quadratic", "bezier"]
                            SettingsChip {
                                required property string modelData
                                readonly property string fit: win.plotInfo.controls.fit || ""
                                text: modelData.charAt(0).toUpperCase() + modelData.slice(1)
                                // Left unsaid, a plot is none.
                                readonly property string shown: fit === "true" ? "straight" : fit === "false" ? "none"
                                    : fit !== "" ? fit : "none"
                                on: shown === modelData
                                onClicked: win.setPlot("fit", modelData)
                            }
                        }
                    }
                }

                // Size, and what only some kinds have.
                Column {
                    width: parent.width
                    spacing: 6
                    SettingsLabel {
                        visible: axes.labelsOk || ["line", "bar", "hbar", "hstacked", "area", "stacked", "step", "scatter", "histogram", "candle"].indexOf(axes.kind) >= 0
                        text: "Options"
                    }
                    Flow {
                        width: parent.width
                        spacing: 6
                        SettingsCheck {
                            visible: axes.labelsOk
                            flag: "labels"
                            onValue: "both"
                            text: "Coordinates"
                        }
                        SettingsCheck {
                            visible: ["line", "bar", "hbar", "hstacked", "area", "stacked", "step", "scatter", "histogram"].indexOf(axes.kind) >= 0
                            flag: "legend"
                            automatic: axes.current.length > 1 ? 1 : 0
                            text: "Legend"
                        }
                        SettingsCheck {
                            visible: ["line", "area", "scatter"].indexOf(axes.kind) >= 0
                            flag: "points"
                            automatic: 1
                            text: "Points"
                        }
                    }
                    Row {
                        visible: win.plotInfo.controls.type === "candle"
                        spacing: 8
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "k (std devs in body)"
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                        SettingsField {
                            width: Math.round(win.smallSize * 3.6) + 20
                            maximumLength: 3
                            inputMethodHints: Qt.ImhDigitsOnly
                            validator: IntValidator { bottom: 1; top: 999 }
                            text: win.plotInfo.controls.k || ""
                            placeholderText: "1"
                            onCommitted: function(value) { win.setPlot("k", value) }
                        }
                    }
                    Row {
                        visible: win.plotInfo.controls.type === "histogram"
                        spacing: 8
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "Bins"
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                        SettingsField {
                            width: Math.round(win.smallSize * 3.6) + 20
                            maximumLength: 3
                            inputMethodHints: Qt.ImhDigitsOnly
                            validator: IntValidator { bottom: 1; top: 999 }
                            text: win.plotInfo.controls.bins || ""
                            placeholderText: "auto"
                            onCommitted: function(value) { win.setPlot("bins", value) }
                        }
                    }
                    SettingsLabel {
                        visible: win.plotInfo.controls.type === "contour"
                        text: "Contours"
                    }
                    Flow {
                        visible: win.plotInfo.controls.type === "contour"
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: [["Shaded", ""], ["Lines", "false"], ["None", "none"]]
                            SettingsChip {
                                required property var modelData
                                text: modelData[0]
                                on: modelData[1] === (win.plotInfo.controls.shade === "true" ? "" : win.plotInfo.controls.shade || "")
                                onClicked: win.setPlot("shade", modelData[1])
                            }
                        }
                    }
                    SettingsLabel {
                        visible: win.plotInfo.controls.type === "contour"
                        text: "Background"
                    }
                    // Three choices, written as one: `detail mono muted`.
                    Column {
                        id: backgroundChoice
                        visible: win.plotInfo.controls.type === "contour"
                        width: parent.width
                        spacing: 6
                        readonly property var words: {
                            var raw = win.plotInfo.controls.map || "";
                            return raw === "true" ? ["outline"] : raw === "false" ? [] : raw.split(" ");
                        }
                        readonly property string backing: words.indexOf("detail") >= 0 ? "detail"
                            : words.join("").length > 0 ? "outline" : ""
                        readonly property string hue: words.indexOf("mono") >= 0 ? "mono" : "color"
                        readonly property string strength: words.indexOf("sharp") >= 0 ? "sharp" : "muted"
                        function choose(layer, hue, strength) {
                            win.setPlot("map", layer.length > 0 ? [layer, hue, strength].join(" ") : "");
                        }
                        Flow {
                            width: parent.width
                            spacing: 6
                            Repeater {
                                model: [["Off", ""], ["Outline", "outline"], ["Detail", "detail"]]
                                SettingsChip {
                                    required property var modelData
                                    text: modelData[0]
                                    on: modelData[1] === backgroundChoice.backing
                                    onClicked: backgroundChoice.choose(modelData[1], backgroundChoice.hue, backgroundChoice.strength)
                                }
                            }
                        }
                        Flow {
                            visible: backgroundChoice.backing.length > 0
                            width: parent.width
                            spacing: 6
                            Repeater {
                                model: [["Mono", "mono"], ["Color", "color"]]
                                SettingsChip {
                                    required property var modelData
                                    text: modelData[0]
                                    on: modelData[1] === backgroundChoice.hue
                                    onClicked: backgroundChoice.choose(backgroundChoice.backing, modelData[1], backgroundChoice.strength)
                                }
                            }
                        }
                        Flow {
                            visible: backgroundChoice.backing.length > 0
                            width: parent.width
                            spacing: 6
                            Repeater {
                                model: [["Muted", "muted"], ["Sharp", "sharp"]]
                                SettingsChip {
                                    required property var modelData
                                    text: modelData[0]
                                    on: modelData[1] === backgroundChoice.strength
                                    onClicked: backgroundChoice.choose(backgroundChoice.backing, backgroundChoice.hue, modelData[1])
                                }
                            }
                        }
                    }
                    Row {
                        visible: win.plotInfo.controls.type === "contour"
                        spacing: 8
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "Levels"
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                        SettingsField {
                            width: Math.round(win.smallSize * 3.6) + 20
                            maximumLength: 2
                            inputMethodHints: Qt.ImhDigitsOnly
                            validator: IntValidator { bottom: 2; top: 30 }
                            text: win.plotInfo.controls.levels || ""
                            placeholderText: "8"
                            onCommitted: function(value) { win.setPlot("levels", value) }
                        }
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "2..30"
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                    }
                }

                // A `Color` column of the data may color the marks.
                Column {
                    visible: axes.colorOk
                    width: parent.width
                    spacing: 6
                    SettingsLabel {
                        visible: axes.colorOk
                        text: "Color"
                    }
                    Flow {
                        visible: axes.colorOk
                        width: parent.width
                        spacing: 6
                        Repeater {
                            model: [""].concat(axes.colorCols)
                            SettingsChip {
                                required property string modelData
                                text: modelData || "palette"
                                on: (win.plotInfo.controls.color || "") === modelData
                                onClicked: win.setPlot("color", modelData)
                            }
                        }
                    }
                }

                // The colors: a palette as a tile of its swatches, the first the major one.
                Column {
                    width: parent.width
                    spacing: 6
                    SettingsLabel { text: "Palette" }
                    Flickable {
                        id: palFlick
                        width: parent.width
                        readonly property real tileH: Math.round(tilesFlick.tile * 0.62)
                        // A row and a half, so that there is more to find, until
                        // dragged to another height by the grip below.
                        height: win.palettePref > 0
                            ? Math.max(tileH * 0.6, Math.min(win.palettePref, palTiles.height))
                            : Math.min(tileH * 1.5 + 3, palTiles.height)
                        contentHeight: palTiles.height
                        clip: true
                        boundsBehavior: Flickable.StopAtBounds
                        ScrollBar.vertical: ScrollBar { policy: ScrollBar.AlwaysOn; width: 8 }
                        Flow {
                            id: palTiles
                            width: palFlick.width - 10
                            spacing: 6
                            Repeater {
                            model: win.plotInfo.palettes || []
                            Rectangle {
                                id: palBox
                                required property var modelData
                                readonly property bool on: (win.plotInfo.controls.palette || "classic") === modelData.name
                                width: tilesFlick.tile
                                height: Math.round(tilesFlick.tile * 0.62)
                                radius: 8
                                color: on ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.2)
                                    : palArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.09) : win.panelColor
                                border.width: on || activeFocus ? 2 : 1
                                border.color: on || activeFocus ? win.accentColor : win.lineColor
                                property bool navStop: true
                                Keys.onPressed: function(event) {
                                    if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                                        win.setPlot("palette", modelData.name === "classic" ? "" : modelData.name);
                                        event.accepted = true;
                                    }
                                }
                                onActiveFocusChanged: if (activeFocus) {
                                    if (y < palFlick.contentY) palFlick.contentY = y;
                                    else if (y + height > palFlick.contentY + palFlick.height) palFlick.contentY = y + height - palFlick.height;
                                }
                                Behavior on color { ColorAnimation { duration: 120 } }
                                Row {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    y: 8
                                    spacing: 2
                                    Repeater {
                                        model: palBox.modelData.colors
                                        Rectangle {
                                            required property string modelData
                                            required property int index
                                            width: Math.floor((palBox.width - 24) / 8)
                                            // The first, the major color, is the tallest.
                                            height: index === 0 ? 18 : 12
                                            y: index === 0 ? 0 : 6
                                            radius: 2
                                            color: modelData
                                        }
                                    }
                                }
                                Text {
                                    anchors.horizontalCenter: parent.horizontalCenter
                                    anchors.bottom: parent.bottom
                                    anchors.bottomMargin: 5
                                    color: palBox.on ? win.accentColor : win.mutedColor
                                    font.family: win.font.family
                                    font.pixelSize: win.smallSize - 1
                                    text: palBox.modelData.name
                                }
                                MouseArea {
                                    id: palArea
                                    anchors.fill: parent
                                    hoverEnabled: true
                                    cursorShape: Qt.PointingHandCursor
                                    onClicked: win.setPlot("palette", palBox.modelData.name === "classic" ? "" : palBox.modelData.name)
                                }
                            }
                        }
                        }
                    }
                    // A grip under the palettes: drag it to show more or fewer.
                    Item {
                        width: parent.width
                        height: 10
                        Rectangle {
                            anchors.centerIn: parent
                            width: 36
                            height: 3
                            radius: 2
                            color: palGrip.containsMouse || palGrip.pressed ? win.accentColor : win.lineColor
                        }
                        MouseArea {
                            id: palGrip
                            anchors.fill: parent
                            hoverEnabled: true
                            cursorShape: Qt.SplitVCursor
                            property real startY: 0
                            property real startHeight: 0
                            onPressed: function(mouse) {
                                startY = mapToItem(settingsColumn, mouse.x, mouse.y).y;
                                startHeight = palFlick.height;
                            }
                            onPositionChanged: function(mouse) {
                                if (pressed)
                                    win.palettePref = Math.max(1, startHeight + mapToItem(settingsColumn, mouse.x, mouse.y).y - startY);
                            }
                        }
                    }
                }

                // The size of the picture in a report or an export, in pixels; the pane
                // here is drawn to fill the space it has.
                Column {
                    width: parent.width
                    spacing: 6
                    SettingsLabel { text: "Size in reports" }
                    Row {
                        spacing: 8
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "Width"
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                        SettingsField {
                            width: Math.round(win.smallSize * 4.6) + 20
                            maximumLength: 4
                            inputMethodHints: Qt.ImhDigitsOnly
                            validator: IntValidator { bottom: 100; top: 4000 }
                            id: widthField
                            // Left and Right pass between the two, the number selected to type over.
                            onActiveFocusChanged: if (activeFocus) selectAll()
                            Keys.onRightPressed: function(event) { heightField.forceActiveFocus(); event.accepted = true; }
                            Keys.onLeftPressed: function(event) { event.accepted = true; }
                            // Tab goes on to Height, then to the next section.
                            Keys.onTabPressed: function(event) { heightField.forceActiveFocus(); event.accepted = true; }
                            text: win.plotInfo.controls.width || ""
                            placeholderText: "640"
                            onCommitted: function(value) { win.setPlot("width", value) }
                        }
                        Text {
                            anchors.verticalCenter: parent.verticalCenter
                            text: "Height"
                            color: win.mutedColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                        SettingsField {
                            width: Math.round(win.smallSize * 4.6) + 20
                            maximumLength: 4
                            inputMethodHints: Qt.ImhDigitsOnly
                            validator: IntValidator { bottom: 100; top: 4000 }
                            id: heightField
                            onActiveFocusChanged: if (activeFocus) selectAll()
                            Keys.onLeftPressed: function(event) { widthField.forceActiveFocus(); event.accepted = true; }
                            Keys.onRightPressed: function(event) { event.accepted = true; }
                            // Shift+Tab goes back to Width, then to the section before.
                            Keys.onBacktabPressed: function(event) { widthField.forceActiveFocus(); event.accepted = true; }
                            text: win.plotInfo.controls.height || ""
                            placeholderText: "360"
                            onCommitted: function(value) { win.setPlot("height", value) }
                        }
                    }
                }

                PopupButton {
                    anchors.horizontalCenter: parent.horizontalCenter
                    text: "Delete Plot"
                    danger: true
                    property bool navStop: true
                    onClicked: {
                        deletePlotDialog.plot = win.plotNames[win.plotIndex];
                        deletePlotDialog.open();
                    }
                }
            }
        }
    }

    // A field for an expression that can be opened out over several lines, with
    // Ctrl+V (the Control key itself, on a Mac) or the arrow at its right. It is
    // kept on one line in the file: opened out, each `|>` starts a line, and
    // the lines are joined again when it is left (or with Ctrl+Enter).
    component SettingsText: Item {
        id: box
        property string value: ""
        property string placeholderText: ""
        property bool multi: false
        signal committed(string value)
        function joined(t) { return t.replace(/\s*\n\s*/g, " ").trim(); }
        function spread(t) { return t.replace(/\s*\|>\s*/g, "\n|> ").replace(/^\n/, ""); }
        function load() { edit.text = multi ? spread(value) : joined(value); }
        function commit() {
            var t = joined(edit.text);
            if (t !== joined(value))
                committed(t);
        }
        function toggle() {
            var t = joined(edit.text);
            multi = !multi;
            edit.text = multi ? spread(t) : t;
            edit.forceActiveFocus();
        }
        onValueChanged: if (!edit.activeFocus) load()
        Component.onCompleted: load()
        width: parent ? parent.width : 0
        height: multi ? Math.max(win.fontSize * 7, edit.contentHeight + 16) : Math.round(win.smallSize * 1.3) + 16
        Rectangle {
            anchors.fill: parent
            radius: 6
            color: win.panelColor
            border.width: edit.activeFocus ? 2 : 1
            border.color: edit.activeFocus ? win.accentColor : win.lineColor
        }
        TextArea {
            id: edit
            property bool navStop: true
            Keys.onTabPressed: function(event) { win.settingsStep(1); event.accepted = true; }
            Keys.onBacktabPressed: function(event) { win.settingsStep(-1); event.accepted = true; }
            anchors.fill: parent
            anchors.rightMargin: 24
            background: null
            selectByMouse: true
            wrapMode: box.multi ? TextEdit.Wrap : TextEdit.NoWrap
            color: win.textColor
            placeholderText: box.placeholderText
            placeholderTextColor: win.mutedColor
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.smallSize
            leftPadding: 10
            rightPadding: 4
            topPadding: 7
            bottomPadding: 7
            Keys.onPressed: function(event) {
                if (event.key === Qt.Key_V && (event.modifiers & Qt.MetaModifier)) {
                    box.toggle();
                    event.accepted = true;
                } else if (event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                    // One line: Enter says it. Several: Ctrl+Enter does, and Enter is a new line.
                    if (!box.multi || (event.modifiers & (Qt.ControlModifier | Qt.MetaModifier))) {
                        box.commit();
                        event.accepted = true;
                    }
                }
            }
            onActiveFocusChanged: if (!activeFocus) box.commit()
        }
        Text {
            x: parent.width - 20
            y: 6
            text: box.multi ? "\u2303" : "\u2304"
            color: win.mutedColor
            font.pixelSize: win.smallSize + 2
            MouseArea {
                anchors.fill: parent
                anchors.margins: -4
                cursorShape: Qt.PointingHandCursor
                onClicked: box.toggle()
            }
        }
    }

    // A box to tick for a control of the plot that is true or false.
    component SettingsCheck: Rectangle {
        id: check
        property string flag
        property string text
        // For a control of an axis: which, `x` or `y`; it is `x`, `y` or `both`.
        property string axis: ""
        // What turns on one that is not of an axis: `true`, or `both`.
        property string onValue: "true"
        // For one the plot decides when it is left out: what it decides, 1 or 0.
        property int automatic: -1
        readonly property string raw: win.plotInfo.controls[flag] || ""
        readonly property bool hasX: raw === "both" || raw === "true" || raw === "x"
        readonly property bool hasY: raw === "both" || raw === "true" || raw === "y"
        readonly property bool on: axis === "x" ? hasX : axis === "y" ? hasY
            : raw === "" && automatic >= 0 ? automatic === 1 : (raw === "true" || raw === "both")
        // All one length, that of the longest label, and set against the left.
        TextMetrics {
            id: longest
            font.family: win.font.family
            font.pixelSize: win.smallSize - 1
            text: "Coordinates"
        }
        width: Math.ceil(longest.advanceWidth) + 24
        height: Math.round(win.smallSize * 1.9)
        radius: 6
        color: on ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
            : toggleArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.09) : win.panelColor
        border.width: activeFocus ? 2 : 1
        border.color: on || activeFocus ? win.accentColor : win.lineColor
        property bool navStop: true
        Keys.onPressed: function(event) {
            if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                check.toggle();
                event.accepted = true;
            }
        }
        function toggle() {
            if (check.axis !== "") {
                var x = check.axis === "x" ? !check.hasX : check.hasX;
                var y = check.axis === "y" ? !check.hasY : check.hasY;
                win.setPlot(check.flag, x && y ? "both" : x ? "x" : y ? "y" : "");
            } else if (check.automatic >= 0) {
                win.setPlot(check.flag, check.on ? "false" : "true");
            } else {
                win.setPlot(check.flag, check.on ? "" : check.onValue);
            }
        }
        Behavior on color { ColorAnimation { duration: 120 } }
        Text {
            anchors.centerIn: parent
            color: check.on ? win.accentColor : win.textColor
            font.family: win.font.family
            font.pixelSize: win.smallSize - 1
            text: check.text
        }
        MouseArea {
            id: toggleArea
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: check.toggle()
        }
    }

    // A small heading in the settings.
    component SettingsLabel: Text {
        color: win.mutedColor
        font.family: win.font.family
        font.pixelSize: win.smallSize - 1
        font.weight: Font.DemiBold
        font.letterSpacing: 1
        font.capitalization: Font.AllUppercase
    }

    // A one-line field that says what it holds when it is left or Enter is
    // pressed, and only then.
    component SettingsField: TextField {
        id: field
        property bool navStop: true
        // A Tab moves to the next section of the settings, never into the text.
        Keys.onTabPressed: function(event) { win.settingsStep(1); event.accepted = true; }
        Keys.onBacktabPressed: function(event) { win.settingsStep(-1); event.accepted = true; }
        signal committed(string value)
        selectByMouse: true
        color: win.textColor
        placeholderTextColor: win.mutedColor
        font.family: win.font.family
        font.features: win.font.features
        font.pixelSize: win.smallSize
        leftPadding: 10
        rightPadding: 10
        topPadding: 7
        bottomPadding: 7
        background: Rectangle {
            radius: 6
            color: win.panelColor
            border.width: field.activeFocus ? 2 : 1
            border.color: field.activeFocus ? win.accentColor : win.lineColor
        }
        onEditingFinished: {
            if (text.trim() !== field.committedText) {
                committed(text.trim());
                field.committedText = text.trim();
            }
        }
        property string committedText: ""
        onActiveFocusChanged: {
            if (activeFocus)
                committedText = text.trim();
            else
                cursorPosition = 0;
        }
        // A long text is shown from its start, not scrolled to its end.
        onTextChanged: if (!activeFocus) cursorPosition = 0
        horizontalAlignment: TextInput.AlignLeft
    }

    // A column to choose, as a pill; ticked ones are filled.
    component SettingsChip: Rectangle {
        id: chip
        property string text
        property bool on: false
        property bool tick: false
        signal clicked()
        implicitWidth: chipText.implicitWidth + 22
        implicitHeight: win.fontSize * 1.8
        radius: height / 2
        color: on ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
            : chipArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.09) : win.panelColor
        border.width: activeFocus ? 2 : 1
        border.color: on || activeFocus ? win.accentColor : win.lineColor
        property bool navStop: true
        Keys.onPressed: function(event) {
            if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                // The chips are made afresh when the plot changes: the one
                // pressed takes the focus back as it is made.
                win.chipRefocus = chip.text + "|" + chip.parent;
                chip.clicked();
                event.accepted = true;
            }
        }
        Component.onCompleted: if (win.chipRefocus === chip.text + "|" + chip.parent) {
            win.chipRefocus = "";
            Qt.callLater(function() { chip.forceActiveFocus(); });
        }
        Behavior on color { ColorAnimation { duration: 120 } }
        Text {
            id: chipText
            anchors.centerIn: parent
            color: chip.on ? win.accentColor : win.textColor
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.smallSize
            text: (chip.tick && chip.on ? "✓ " : "") + chip.text
        }
        MouseArea {
            id: chipArea
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: chip.clicked()
        }
    }

    // A gear, in one ink: eight teeth round a hole.
    // A window in small, the part the settings take filled in: its right side,
    // or its foot.
    component PlaceGlyph: Rectangle {
        property bool below: place === "bottom"
        // "left", "top" or "bottom", for the notes: the part filled.
        property string place: ""
        // The filled part at the left, not the right; the foot stays the foot.
        property bool mirror: place === "left"
        property bool above: place === "top"
        property color ink: win.mutedColor
        width: Math.round(win.fontSize * 1.15)
        height: Math.round(win.fontSize * 0.95)
        radius: 2
        color: "transparent"
        border.width: 1
        border.color: ink
        Rectangle {
            x: parent.below || parent.above || parent.mirror ? 2 : parent.width - width - 2
            y: parent.below ? parent.height - height - 2 : 2
            width: parent.below || parent.above ? parent.width - 4 : Math.round(parent.width * 0.35)
            height: parent.below || parent.above ? Math.round(parent.height * 0.35) : parent.height - 4
            color: parent.ink
        }
    }

    component GearIcon: Canvas {
        id: gear
        property color ink: win.textColor
        onInkChanged: requestPaint()
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        onPaint: {
            var c = getContext("2d");
            c.reset();
            if (width < 4 || height < 4)
                return;
            var cx = width / 2, cy = height / 2, m = Math.min(width, height) / 2;
            c.strokeStyle = ink;
            c.lineWidth = Math.max(1.4, m * 0.14);
            c.lineJoin = "round";
            c.beginPath();
            var teeth = 8, rad = Math.PI / 180;
            for (var k = 0; k < teeth; k++) {
                var a = k * 360 / teeth;
                var steps = [[a - 17, 0.68], [a - 11, 0.98], [a + 11, 0.98], [a + 17, 0.68]];
                for (var i = 0; i < steps.length; i++) {
                    var x = cx + m * 0.94 * steps[i][1] * Math.cos(steps[i][0] * rad);
                    var y = cy + m * 0.94 * steps[i][1] * Math.sin(steps[i][0] * rad);
                    if (k === 0 && i === 0)
                        c.moveTo(x, y);
                    else
                        c.lineTo(x, y);
                }
            }
            c.closePath();
            c.stroke();
            c.beginPath();
            c.arc(cx, cy, m * 0.3, 0, 2 * Math.PI);
            c.stroke();
        }
    }

    // A picture of a kind of plot, in one ink.
    component KindIcon: Canvas {
        id: icon
        property string kind: ""
        property color ink: win.textColor
        onKindChanged: requestPaint()
        onInkChanged: requestPaint()
        onWidthChanged: requestPaint()
        onHeightChanged: requestPaint()
        onPaint: {
            var c = getContext("2d");
            c.reset();
            var w = width, h = height;
            if (w < 4 || h < 4)
                return;
            c.strokeStyle = ink;
            c.fillStyle = ink;
            c.lineWidth = 1.8;
            c.lineJoin = "round";
            c.lineCap = "round";
            function line(pts, fillAlpha) {
                c.beginPath();
                c.moveTo(pts[0][0] * w, pts[0][1] * h);
                for (var i = 1; i < pts.length; i++)
                    c.lineTo(pts[i][0] * w, pts[i][1] * h);
                if (fillAlpha > 0) {
                    c.lineTo(pts[pts.length - 1][0] * w, h * 0.95);
                    c.lineTo(pts[0][0] * w, h * 0.95);
                    c.closePath();
                    c.globalAlpha = fillAlpha;
                    c.fill();
                    c.globalAlpha = 1;
                    c.beginPath();
                    c.moveTo(pts[0][0] * w, pts[0][1] * h);
                    for (var j = 1; j < pts.length; j++)
                        c.lineTo(pts[j][0] * w, pts[j][1] * h);
                }
                c.stroke();
            }
            function box(x, y, bw, bh, alpha) {
                c.globalAlpha = alpha;
                c.fillRect(x * w, y * h, bw * w, bh * h);
                c.globalAlpha = 1;
            }
            function dot(x, y, r, alpha) {
                c.beginPath();
                c.arc(x * w, y * h, r * Math.min(w, h), 0, 2 * Math.PI);
                c.globalAlpha = alpha;
                c.fill();
                c.globalAlpha = 1;
            }
            var m = Math.min(w, h);
            switch (kind) {
            case "line":
                line([[0.04, 0.8], [0.32, 0.4], [0.56, 0.62], [0.96, 0.12]], 0);
                break;
            case "bar":
                box(0.08, 0.5, 0.22, 0.45, 0.9); box(0.39, 0.15, 0.22, 0.8, 0.9); box(0.7, 0.35, 0.22, 0.6, 0.9);
                break;
            case "pie":
            case "donut":
                c.beginPath();
                c.arc(w / 2, h / 2, m * 0.46, 0, 2 * Math.PI);
                c.stroke();
                if (kind === "pie") {
                    c.beginPath();
                    c.moveTo(w / 2, h / 2);
                    c.arc(w / 2, h / 2, m * 0.46, -Math.PI / 2, Math.PI * 0.35);
                    c.closePath();
                    c.fill();
                } else {
                    c.lineWidth = m * 0.2;
                    c.beginPath();
                    c.arc(w / 2, h / 2, m * 0.33, -Math.PI / 2, Math.PI * 0.35);
                    c.stroke();
                }
                break;
            case "candle":
                line([[0.28, 0.1], [0.28, 0.9]], 0); line([[0.72, 0.2], [0.72, 0.8]], 0);
                box(0.2, 0.3, 0.16, 0.38, 1); box(0.64, 0.38, 0.16, 0.32, 1);
                break;
            case "scatter":
                dot(0.15, 0.75, 0.06, 1); dot(0.35, 0.5, 0.06, 1); dot(0.5, 0.65, 0.06, 1); dot(0.7, 0.3, 0.06, 1); dot(0.88, 0.2, 0.06, 1); dot(0.6, 0.45, 0.06, 1);
                break;
            case "area":
                line([[0.04, 0.7], [0.32, 0.35], [0.6, 0.55], [0.96, 0.15]], 0.35);
                break;
            case "stacked":
                box(0.1, 0.55, 0.22, 0.4, 0.95); box(0.1, 0.3, 0.22, 0.25, 0.45);
                box(0.43, 0.4, 0.22, 0.55, 0.95); box(0.43, 0.1, 0.22, 0.3, 0.45);
                box(0.76, 0.65, 0.18, 0.3, 0.95); box(0.76, 0.45, 0.18, 0.2, 0.45);
                break;
            case "step":
                line([[0.04, 0.75], [0.3, 0.75], [0.3, 0.4], [0.55, 0.4], [0.55, 0.6], [0.78, 0.6], [0.78, 0.15], [0.96, 0.15]], 0);
                break;
            case "histogram":
                box(0.05, 0.62, 0.17, 0.33, 0.9); box(0.22, 0.35, 0.17, 0.6, 0.9); box(0.39, 0.08, 0.17, 0.87, 0.9); box(0.56, 0.3, 0.17, 0.65, 0.9); box(0.73, 0.68, 0.17, 0.27, 0.9);
                break;
            case "box":
                line([[0.5, 0.05], [0.5, 0.25]], 0); line([[0.5, 0.7], [0.5, 0.95]], 0);
                line([[0.35, 0.05], [0.65, 0.05]], 0); line([[0.35, 0.95], [0.65, 0.95]], 0);
                box(0.25, 0.25, 0.5, 0.45, 0.5);
                c.strokeRect(0.25 * w, 0.25 * h, 0.5 * w, 0.45 * h);
                line([[0.25, 0.47], [0.75, 0.47]], 0);
                break;
            case "heatmap":
                for (var r = 0; r < 3; r++)
                    for (var q = 0; q < 3; q++)
                        box(0.1 + q * 0.29, 0.08 + r * 0.29, 0.26, 0.26, 0.15 + 0.4 * ((r * 2 + q * 3) % 5) / 4 + 0.3 * (r === q ? 1 : 0));
                break;
            case "contour":
                for (var ring = 3; ring >= 1; ring--)
                    dot(0.5 - ring * 0.04, 0.5 + ring * 0.02, ring * 0.14, 0.3);
                break;
            case "hbar":
                box(0.08, 0.08, 0.86, 0.22, 0.9); box(0.08, 0.39, 0.62, 0.22, 0.9); box(0.08, 0.7, 0.4, 0.22, 0.9);
                break;
            case "hstacked":
                box(0.08, 0.08, 0.5, 0.22, 0.95); box(0.58, 0.08, 0.36, 0.22, 0.45);
                box(0.08, 0.39, 0.36, 0.22, 0.95); box(0.44, 0.39, 0.28, 0.22, 0.45);
                box(0.08, 0.7, 0.24, 0.22, 0.95); box(0.32, 0.7, 0.18, 0.22, 0.45);
                break;
            case "waterfall":
                box(0.06, 0.5, 0.17, 0.45, 0.9); box(0.29, 0.15, 0.17, 0.35, 0.9); box(0.52, 0.15, 0.17, 0.25, 0.45); box(0.75, 0.4, 0.17, 0.55, 0.9);
                break;
            case "bubble":
                dot(0.25, 0.65, 0.12, 0.55); dot(0.55, 0.4, 0.2, 0.55); dot(0.82, 0.7, 0.08, 0.55);
                break;
            }
        }
    }

    // The entries of the right-click menu, close set.
    // One side of the cells copied or cut: a line, or dashes when cut.
    component MarkEdge: Item {
        property bool dashed: win.outline !== null && win.outline.cut
        readonly property bool across: width >= height
        readonly property real length: across ? width : height
        Rectangle {
            visible: !parent.dashed
            anchors.fill: parent
            color: win.accentColor
        }
        Repeater {
            model: parent.dashed ? Math.ceil(parent.length / 8) : 0
            Rectangle {
                required property int index
                x: parent.across ? index * 8 : 0
                y: parent.across ? 0 : index * 8
                width: parent.across ? Math.min(4, parent.length - x) : parent.width
                height: parent.across ? parent.height : Math.min(4, parent.length - y)
                color: win.accentColor
            }
        }
    }

    // Text of a Set popup or help pane, to be selected with the mouse and copied.
    component SelectText: TextEdit {
        readOnly: true
        selectByMouse: true
        selectionColor: win.accentColor
        selectedTextColor: win.pageColor
        textFormat: TextEdit.PlainText
    }

    // Over a list row whose text can be copied: a drag selects within the text
    // it started on, and only a click that did not drag picks the row.
    component RowSelect: MouseArea {
        id: rowSelect
        property var texts: []
        property var from: null
        property int anchor: 0
        property real pressX: 0
        property bool dragged: false
        signal picked()
        signal chosen()
        function at(text, x) { return text.positionAt(text.mapFromItem(rowSelect, x, 0).x, text.height / 2); }
        hoverEnabled: true
        preventStealing: true
        onPressed: function(mouse) {
            dragged = false;
            pressX = mouse.x;
            from = null;
            for (var i = 0; i < texts.length; i++) {
                texts[i].deselect();
                var x = texts[i].mapFromItem(rowSelect, mouse.x, 0).x;
                if (texts[i].visible && x >= 0 && x <= texts[i].width) {
                    from = texts[i];
                    anchor = at(from, mouse.x);
                }
            }
        }
        onPositionChanged: function(mouse) {
            if (!pressed || !from || (!dragged && Math.abs(mouse.x - pressX) < 4))
                return;
            dragged = true;
            from.forceActiveFocus();
            from.select(anchor, at(from, mouse.x));
        }
        onClicked: if (!dragged) picked()
        onDoubleClicked: chosen()
    }

    // A small button of the column popup, which looks like one whether the
    // mouse is over it or not: filled with the accent when it is the one
    // Enter would mean, outlined otherwise.
    component PopupButton: Rectangle {
        id: popupButton
        property string text: ""
        property bool primary: false
        // Quieter text, for a button off to the side of the main ones.
        property bool muted: false
        // Red, for a button that deletes.
        property bool danger: false
        readonly property color red: "#b5615c"
        signal clicked()
        implicitWidth: Math.max(label.implicitWidth + 16, Math.round(win.captionSize * 4.2))
        implicitHeight: Math.round(win.captionSize * 2)
        radius: 3
        activeFocusOnTab: true
        Keys.onReturnPressed: if (enabled) popupButton.clicked()
        Keys.onEnterPressed: if (enabled) popupButton.clicked()
        Keys.onSpacePressed: if (enabled) popupButton.clicked()
        Keys.onTabPressed: function(event) { event.accepted = win.cycle(popupButton, 1); }
        Keys.onBacktabPressed: function(event) { event.accepted = win.cycle(popupButton, -1); }
        // With the keyboard on it, a thick accent border and a tint, so that
        // Tab shows where it has got to.
        color: primary
            ? (press.containsMouse ? Qt.lighter(win.accentColor, 1.15) : win.accentColor)
            : activeFocus ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
            : (press.containsMouse ? win.lineColor : "transparent")
        border.width: activeFocus ? 2 : primary ? 0 : 1
        border.color: activeFocus ? (primary ? win.textColor : win.accentColor) : danger ? red : win.lineColor
        Text {
            id: label
            anchors.centerIn: parent
            text: popupButton.text
            color: popupButton.primary ? win.pageColor
                : popupButton.danger ? popupButton.red
                : popupButton.muted ? win.mutedColor : win.textColor
            font.family: win.font.family
            font.pixelSize: win.captionSize
            font.bold: popupButton.primary
        }
        MouseArea {
            id: press
            anchors.fill: parent
            hoverEnabled: true
            cursorShape: Qt.PointingHandCursor
            onClicked: popupButton.clicked()
        }
    }
    // The edges of the blocks a row is inside, drawn in a cell: the outermost
    // block in full, those inside it fainter and stepped in, so that they
    // read as boxes within a box. Only the first and last cells of a row
    // draw the sides, and the first and last of a block the top and bottom.
    component RowBox: Item {
        id: box
        property int row
        property bool first
        property bool last
        anchors.fill: parent
        readonly property var info: win.boxRows[row]
        function tone(d) {
            var c = win.blockLineColor;
            return d === 0 ? c : Qt.rgba(c.r, c.g, c.b, c.a * (d === 1 ? 0.55 : 0.35));
        }
        function weight(d) { return d === 0 ? 2 : 1; }
        function inset(d) { return d === 0 ? 0 : d * 2 + 1; }
        Repeater {
            model: box.info && box.first ? box.info.c : []
            Rectangle {
                required property int modelData
                x: box.inset(modelData); width: box.weight(modelData); height: box.height
                color: box.tone(modelData)
            }
        }
        Repeater {
            model: box.info && box.last ? box.info.c : []
            Rectangle {
                required property int modelData
                x: box.width - width - box.inset(modelData); width: box.weight(modelData); height: box.height
                color: box.tone(modelData)
            }
        }
        Repeater {
            model: box.info ? box.info.t : []
            Rectangle {
                required property int modelData
                x: box.first ? box.inset(modelData) : 0
                width: box.width - x - (box.last ? box.inset(modelData) : 0)
                height: box.weight(modelData)
                color: box.tone(modelData)
            }
        }
        Repeater {
            model: box.info ? box.info.b : []
            Rectangle {
                required property int modelData
                x: box.first ? box.inset(modelData) : 0
                width: box.width - x - (box.last ? box.inset(modelData) : 0)
                height: box.weight(modelData)
                y: box.height - height
                color: box.tone(modelData)
            }
        }
    }
    // The sides of the blocks of columns a column opens and closes, drawn
    // down each of its cells and its header, as RowBox draws rows'.
    component ColBox: Item {
        id: cbox
        property int col
        anchors.fill: parent
        readonly property var info: win.boxCols[col]
        function tone(d) {
            var c = win.blockLineColor;
            return d === 0 ? c : Qt.rgba(c.r, c.g, c.b, c.a * 0.55);
        }
        Repeater {
            model: cbox.info ? cbox.info.l : []
            Rectangle {
                required property int modelData
                x: 0; width: modelData === 0 ? 2 : 1; height: cbox.height
                color: cbox.tone(modelData)
            }
        }
        Repeater {
            model: cbox.info ? cbox.info.r : []
            Rectangle {
                required property int modelData
                x: cbox.width - width; width: modelData === 0 ? 2 : 1; height: cbox.height
                color: cbox.tone(modelData)
            }
        }
    }
    // A button of the style bar. `marking` ones need whole rows or columns
    // selected, and are dimmed otherwise.
    component StyleButton: Rectangle {
        id: styleButton
        property string label
        property bool active: false
        property bool bold: false
        property bool italic: false
        property bool marking: false
        // The keyboard is on it, from F6.
        property bool focused: false
        // A word or a label with an arrow, wider than a single character.
        property bool wide: false
        // A symbol and not a letter: drawn larger, to be read at a glance.
        property bool icon: false
        // A very short name, shown when the pointer rests on it.
        property string tip: ""
        readonly property bool usable: enabled && (!marking || win.canMark)
        signal pressed()
        width: wide ? labelText.implicitWidth + 14 : Math.round(win.fontSize * 1.9)
        height: Math.round(win.fontSize * 1.6)
        radius: 3
        opacity: usable ? 1 : 0.35
        border.width: focused ? 2 : 0
        border.color: win.accentColor
        color: active ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.25)
            : hover.containsMouse && usable ? win.panelColor : "transparent"
        Text {
            id: labelText
            anchors.centerIn: parent
            text: styleButton.label
            color: win.textColor
            font.family: win.font.family
            font.pixelSize: styleButton.icon ? Math.round(win.fontSize * 1.5) : win.smallSize
            font.bold: styleButton.bold
            font.italic: styleButton.italic
        }
        ToolTip.visible: hover.containsMouse && styleButton.tip.length > 0
        ToolTip.text: styleButton.tip
        ToolTip.delay: 500
        MouseArea {
            id: hover
            anchors.fill: parent
            hoverEnabled: true
            onClicked: {
                if (styleButton.usable)
                    styleButton.pressed();
                else if (styleButton.enabled && styleButton.marking)
                    win.warnStyle();
                grid.forceActiveFocus();
            }
        }
    }
    // An entry of a sheet's menu, which its tab and the grid, with the
    // whole sheet selected, both have: `act` names it, `at` is the sheet.
    // What each says, when it shows and what it does is here, once.
    component SheetEntry: MenuEntry {
        property string act
        property int at: 0
        // Besides what the entry asks for itself: whether its menu shows
        // the sheet's entries at all.
        property bool shown: true
        text: win.sheetEntryText(act)
        visible: shown && win.sheetEntryShown(act, at)
        enabled: visible && win.sheetEntryEnabled(act)
        onTriggered: win.sheetEntryRun(act, at)
    }
    component MenuEntry: MenuItem {
        // An entry that does not apply takes no room, and the arrow keys
        // pass it by: so each is also disabled while it is hidden.
        height: visible ? implicitHeight : 0
        activeFocusOnTab: visible
        implicitHeight: Math.round(win.fontSize * 1.75)
        topPadding: 0
        bottomPadding: 0
        leftPadding: 12
        rightPadding: 12
        font.family: win.font.family
        font.features: win.font.features
        font.pixelSize: win.smallSize
    }
    // An entry of the style bar's dropdowns: slimmer, with the setting in force marked.
    component StyleEntry: MenuItem {
        // The setting in force, marked when the list is opened.
        property bool current: false
        // A symbol and not a word: drawn larger.
        property bool glyph: false
        font.bold: current
        Material.foreground: current ? win.accentColor : win.textColor
        // An entry that does not apply takes no room, and the arrow keys
        // pass it by: so each is also disabled while it is hidden.
        height: visible ? implicitHeight : 0
        activeFocusOnTab: visible
        implicitHeight: Math.round(win.fontSize * (glyph ? 1.9 : 1.3))
        topPadding: 0
        bottomPadding: 0
        leftPadding: 8
        rightPadding: 8
        spacing: 0
        font.family: win.font.family
        font.features: win.font.features
        font.pixelSize: glyph ? Math.round(win.fontSize * 1.5) : win.smallSize
    }
    component MenuRule: MenuSeparator {
        height: visible ? implicitHeight : 0
        topPadding: 3
        bottomPadding: 3
    }

    component FooterButton: Rectangle {
        id: button
        property string label
        property bool active: false
        property bool quiet: false
        // Three bars drawn in place of the label: a chart, for the plot pane.
        property bool bars: false
        // A picture of `NoteIcon` in place of the label.
        property string glyph: ""
        // The bars in the accent color, open or not: there is a plot to see.
        property bool lit: false
        property color textColor: win.textColor
        // Said in the footer while the pointer is on it, where there is anything to say.
        property string tip: ""
        signal clicked()
        signal rightClicked()
        signal doubleClicked()
        Keys.onPressed: function(event) {
            if (event.key === Qt.Key_Space || event.key === Qt.Key_Return || event.key === Qt.Key_Enter) {
                button.clicked();
                event.accepted = true;
            }
        }
        Rectangle {
            anchors.fill: parent
            radius: 4
            color: "transparent"
            border.width: 2
            border.color: win.accentColor
            visible: button.activeFocus
        }
        implicitWidth: bars || glyph.length > 0 ? win.fontSize * 2 + 8 : buttonText.implicitWidth + 22
        implicitHeight: win.fontSize * 2
        // In the footer's row these keep their width: the tabs, which can
        // scroll, are what gives way when there is not room for everything.
        Layout.minimumWidth: implicitWidth
        Layout.alignment: Qt.AlignVCenter
        radius: 4
        opacity: enabled ? 1 : 0.35
        color: active ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
            : area.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08) : "transparent"
        Row {
            visible: button.bars
            anchors.centerIn: parent
            spacing: Math.max(1, Math.round(win.fontSize * 0.12))
            Repeater {
                model: [0.45, 0.95, 0.7]
                Rectangle {
                    required property real modelData
                    width: Math.max(3, Math.round(win.fontSize * 0.28))
                    height: Math.round(win.fontSize * modelData)
                    y: Math.round(win.fontSize * (0.95 - modelData))
                    radius: 1
                    color: button.active || button.lit ? win.accentColor : button.quiet ? win.mutedColor : button.textColor
                }
            }
        }
        NoteIcon {
            visible: button.glyph.length > 0
            anchors.centerIn: parent
            width: Math.round(win.fontSize * 1.2)
            height: Math.round(win.fontSize * 1.2)
            kind: button.glyph
            ink: button.active || button.lit ? win.accentColor : win.mutedColor
        }
        Text {
            id: buttonText
            visible: !button.bars && button.glyph.length === 0
            anchors.centerIn: parent
            text: button.label
            color: button.quiet ? win.mutedColor : button.textColor
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.smallSize
            font.bold: button.active
        }
        MouseArea {
            id: area
            anchors.fill: parent
            hoverEnabled: true
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onContainsMouseChanged: win.hover(button, containsMouse ? button.tip : "", false)
            Component.onDestruction: win.hover(button, "", false)
            onClicked: function(mouse) {
                if (mouse.button === Qt.RightButton) {
                    button.rightClicked();
                    return;
                }
                button.clicked();
                // One in the notes pane leaves the keyboard there.
                if (!win.inNotes(button))
                    grid.forceActiveFocus();
            }
            onDoubleClicked: function(mouse) {
                if (mouse.button === Qt.LeftButton)
                    button.doubleClicked();
            }
        }
    }

    // ---- context menu ------------------------------------------------------


    // A column's sort and filter. Sorting a sheet of its own rows rearranges
    // them in the file at once, as one step to undo; a calculated sheet is
    // sorted by its expression, which comes to end in `|> sort(...)`; and a
    // table, whose rows are its file's, is sorted in the grid alone. The
    // filter is an expression in which `*` is the cell (filter-by-expression
    // D160, D171): checked as it is typed, with no row read. Apply applies
    // it and stays open, to try another; Enter does the same, and Enter again,
    // with nothing left to apply, closes. Close, Esc, or a click elsewhere,
    // leaves what was last applied. Sorting stays open too. The arrow keys
    // move between the entries, the field and the buttons (filter-box-keys).
    Popup {
        id: columnPopup
        property int col: 0
        // What is wrong with the expression typed, or "".
        property string fault: ""
        readonly property bool sortable: !win.sheet.isConsts
        padding: 8
        width: win.setPopupWidth
        // The filter is written on several lines when it is long: the caret
        // beside the box opens it out, and Enter then starts a line, with
        // Ctrl+Enter to apply.
        property bool multiline: false
        // Smaller than the grid: the controls of Material are made for touch.
        readonly property int textSize: win.fontSize
        readonly property int lineHeight: Math.round(textSize * 1.9)
        // The operators beside it, open, take Escape, Enter and clicks themselves.
        closePolicy: filterHelp.visible ? Popup.NoAutoClose : Popup.CloseOnEscape
        onClosed: win.metaClosed()
        onOpened: Qt.callLater(focusField)
        function focusField() { filterField.forceActiveFocus(); filterField.selectAll(); }

        function openFor(c, item) {
            // Sorting and filtering are off while the sheet has blocks.
            if (win.hasBlocks) {
                win.notice = "Sorting and filtering are off while the sheet has blocks.";
                return;
            }
            col = c;
            parent = item;
            multiline = false;
            // Beside the column, lapping a little over its right edge so
            // that it stays plain whose box it is; to its left, over the
            // column, where there is no room on the right.
            win.placeBeside(columnPopup, item);
            applied = win.filterOf(c);
            filterField.text = applied;
            check();
            open();
            filterField.forceActiveFocus();
            filterField.selectAll();
        }
        function check() {
            fault = file.checkFilter(win.tab, col, filterField.text);
        }
        // Sorting leaves the box open, as applying a filter does, for the
        // filter to be written or changed after: OK or Cancel closes it.
        function sortBy(desc) {
            var c = col;
            filterField.forceActiveFocus();
            win.busy("Sorting\u2026", function() {
                win.sortMark = file.undoMark();
                var problem = file.sortRows(win.tab, c, desc);
                // "…": a big table, sorted on a worker; `sorted` says when.
                if (problem === "\u2026")
                    return;
                if (problem.length > 0)
                    win.notice = problem;
                else
                    win.noteSort(c, desc);
            });
        }
        // Whether the expression typed passes and is not the one in force:
        // what Apply would change.
        readonly property bool changed: fault.length === 0
            && filterField.text.trim() !== applied
        // What this popup last applied: the filter in force, without waiting
        // for it to be set, which happens a frame later behind the spinner.
        property string applied: ""
        // Apply the expression and stay open, to try another.
        function apply() {
            check();
            if (fault.length > 0)
                return false;
            if (changed) {
                applied = filterField.text.trim();
                win.setFilter(col, filterField.text);
            }
            return true;
        }
        // Enter: apply what is typed and stay open; with nothing left to
        // apply, close. An expression with an error is left alone.
        function submit() {
            check();
            if (fault.length > 0)
                return;
            if (changed)
                apply();
            else
                close();
        }
        // The controls the arrow keys visit, top to bottom.
        function order() {
            return [sortAscending, sortDescending, filterField, clearEntry, operatorsButton, applyButton, closeButton]
                .filter(function(it) { return it.visible && it.enabled; });
        }
        // Move focus `by` places along the controls, stopping at the ends.
        function go(by) {
            var items = order(), at = -1;
            for (var i = 0; i < items.length; i++) {
                if (items[i].activeFocus) {
                    at = i;
                    break;
                }
            }
            var to = Math.max(0, Math.min(items.length - 1, (at < 0 ? 2 : at) + by));
            items[to].forceActiveFocus();
        }

        background: Rectangle {
            color: win.overColor
            border.color: win.lineColor
            radius: 3
        }
        contentItem: ColumnLayout {
            // Tab goes round these, the controls of the box in order.
            function ring() { return columnPopup.order(); }
            // F4 goes on to the next Set panel. The window's shortcut does not reach
            // here while a box has the keyboard, so the key is taken as it comes up
            // from the control that has it.
            Keys.onPressed: function(event) {
                if (event.key === Qt.Key_F4) {
                    event.accepted = true;
                    win.cycleMeta((event.modifiers & Qt.ShiftModifier) ? -1 : 1);
                }
            }
            spacing: 4
            Keys.onUpPressed: columnPopup.go(-1)
            Keys.onDownPressed: columnPopup.go(1)
            Keys.onLeftPressed: function(event) {
                if (applyButton.activeFocus || closeButton.activeFocus) columnPopup.go(-1);
                else event.accepted = false;
            }
            Keys.onRightPressed: function(event) {
                if (applyButton.activeFocus || closeButton.activeFocus) columnPopup.go(1);
                else event.accepted = false;
            }
            // A handle to drag the box by, out of the way of the cells
            // it is being used on.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(columnPopup.textSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(columnPopup.textSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: grip.containsMouse || grip.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: grip
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                    property real fromX: 0
                    property real fromY: 0
                    onPressed: function(mouse) {
                        fromX = mouse.x;
                        fromY = mouse.y;
                    }
                    // The handle moves with the box, so its own coordinates
                    // say how far the pointer has gone from where it took hold.
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        columnPopup.x += mouse.x - fromX;
                        columnPopup.y += mouse.y - fromY;
                    }
                }
            }
            MenuEntry {
                id: sortAscending
                visible: columnPopup.sortable
                highlighted: activeFocus
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
                Layout.fillWidth: true
                text: "Sort Ascending"
                implicitHeight: columnPopup.lineHeight
                font.pixelSize: columnPopup.textSize
                onClicked: columnPopup.sortBy(false)
            }
            MenuEntry {
                id: sortDescending
                visible: columnPopup.sortable
                highlighted: activeFocus
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
                Layout.fillWidth: true
                text: "Sort Descending"
                implicitHeight: columnPopup.lineHeight
                font.pixelSize: columnPopup.textSize
                onClicked: columnPopup.sortBy(true)
            }
            Rectangle {
                visible: columnPopup.sortable
                Layout.fillWidth: true
                height: 1
                color: win.lineColor
            }
            SelectText {
                Layout.fillWidth: true
                Layout.maximumWidth: columnPopup.availableWidth
                Layout.topMargin: 4
                text: "Filter"
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: columnPopup.textSize
            }
            Rectangle {
                Layout.fillWidth: true
                Layout.maximumWidth: columnPopup.availableWidth
                implicitHeight: columnPopup.multiline
                    ? Math.round(columnPopup.textSize * 1.5) * 6 + 8
                    : columnPopup.lineHeight + 4
                color: "transparent"
                radius: 2
                border.color: columnPopup.fault.length > 0 ? win.errorColor
                    : filterField.activeFocus ? win.accentColor : win.lineColor
                Flickable {
                    id: filterScroll
                    anchors.fill: parent
                    anchors.leftMargin: 6
                    anchors.rightMargin: caretButton.width + 4
                    anchors.topMargin: columnPopup.multiline ? 4 : 0
                    anchors.bottomMargin: columnPopup.multiline ? 4 : 0
                    clip: true
                    contentWidth: width
                    contentHeight: filterField.contentHeight
                    interactive: columnPopup.multiline
                    boundsBehavior: Flickable.StopAtBounds
                    TextEdit {
                        id: filterField
                        activeFocusOnTab: true
                        Keys.onTabPressed: function(event) { event.accepted = win.cycle(filterField, 1); }
                        Keys.onBacktabPressed: function(event) { event.accepted = win.cycle(filterField, -1); }
                        width: filterScroll.width
                        height: columnPopup.multiline ? Math.max(contentHeight, filterScroll.height) : filterScroll.height
                        verticalAlignment: columnPopup.multiline ? TextEdit.AlignTop : TextEdit.AlignVCenter
                        wrapMode: columnPopup.multiline ? TextEdit.Wrap : TextEdit.NoWrap
                        color: win.textColor
                        selectionColor: win.selectionFill
                        selectByMouse: true
                        font.family: win.monoFamily
                        font.pixelSize: columnPopup.textSize
                        onTextChanged: columnPopup.check()
                        // Undo and redo are the document's, for a filter or a
                        // sort just applied, without waiting for the popup to
                        // close: while the box holds what was applied it has no
                        // typing of its own to undo. Typed over, they are the
                        // box's until it is back as it was applied.
                        function historyKey(event) {
                            if (filterField.text.trim() !== columnPopup.applied)
                                return "";
                            if (event.matches(StandardKey.Undo))
                                return "undo";
                            if (event.matches(StandardKey.Redo)
                                    || ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_Y))
                                return "redo";
                            return "";
                        }
                        Keys.onShortcutOverride: function(event) {
                            if (historyKey(event).length > 0)
                                event.accepted = true;
                        }
                        Keys.onPressed: function(event) {
                            var which = historyKey(event);
                            if (which.length === 0)
                                return;
                            event.accepted = true;
                            if (which === "undo")
                                file.undo();
                            else
                                file.redo();
                            // The filter in force now, which the step brought back.
                            columnPopup.applied = win.filterOf(columnPopup.col);
                            filterField.text = columnPopup.applied;
                        }
                        // One line: a newline is not typed, Enter applies.
                        // Many: Enter starts a line, Ctrl+Enter applies.
                        Keys.onReturnPressed: function(event) {
                            if (columnPopup.multiline && !(event.modifiers & Qt.ControlModifier))
                                event.accepted = false;
                            else
                                columnPopup.submit();
                        }
                        Keys.onEnterPressed: function(event) {
                            if (columnPopup.multiline && !(event.modifiers & Qt.ControlModifier))
                                event.accepted = false;
                            else
                                columnPopup.submit();
                        }
                        // The arrows move the caret, and leave the box only
                        // from its first line going up or its last going down.
                        Keys.onUpPressed: function(event) {
                            if (!columnPopup.multiline || cursorRectangle.y < 1)
                                columnPopup.go(-1);
                            else
                                event.accepted = false;
                        }
                        Keys.onDownPressed: function(event) {
                            if (!columnPopup.multiline
                                    || cursorRectangle.y + cursorRectangle.height >= contentHeight - 1)
                                columnPopup.go(1);
                            else
                                event.accepted = false;
                        }
                        // Keeps the caret in view as a long filter is typed.
                        onCursorRectangleChanged: {
                            var r = cursorRectangle;
                            if (r.y < filterScroll.contentY)
                                filterScroll.contentY = r.y;
                            else if (r.y + r.height > filterScroll.contentY + filterScroll.height)
                                filterScroll.contentY = r.y + r.height - filterScroll.height;
                        }
                        Text {
                            anchors.verticalCenter: columnPopup.multiline ? undefined : parent.verticalCenter
                            visible: filterField.text.length === 0
                            text: "e.g. * >= 3"
                            color: win.mutedColor
                            font: filterField.font
                        }
                    }
                }
                // The caret that opens the box out to several lines, and
                // closes it again.
                Item {
                    id: caretButton
                    anchors.right: parent.right
                    anchors.top: parent.top
                    width: columnPopup.lineHeight
                    height: columnPopup.lineHeight + 4
                    Text {
                        anchors.centerIn: parent
                        text: columnPopup.multiline ? "\u25B4" : "\u25BE"
                        color: caretMouse.containsMouse ? win.accentColor : win.mutedColor
                        font.pixelSize: columnPopup.textSize
                    }
                    MouseArea {
                        id: caretMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: Qt.PointingHandCursor
                        onClicked: {
                            columnPopup.multiline = !columnPopup.multiline;
                            filterField.forceActiveFocus();
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.maximumWidth: columnPopup.availableWidth
                // Room above, where the old rule and the Clear entry were.
                Layout.topMargin: Math.round(columnPopup.textSize * 0.9)
                spacing: 6
                PopupButton {
                    id: clearEntry
                    text: "Clear filter"
                    enabled: columnPopup.applied.length > 0
                    opacity: enabled ? 1 : 0.4
                    // The filter goes, and the popup stays, to write another.
                    onClicked: {
                        columnPopup.applied = "";
                        filterField.text = "";
                        win.setFilter(columnPopup.col, "");
                        filterField.forceActiveFocus();
                    }
                }
                PopupButton {
                    id: operatorsButton
                    text: "Operators"
                    muted: true
                    onClicked: filterHelp.openBeside(columnPopup)
                }
                Item { Layout.fillWidth: true }
                // Lit while there is a passing expression to apply; Close is
                // the filled one otherwise.
                PopupButton {
                    id: applyButton
                    text: "Apply"
                    primary: columnPopup.changed
                    enabled: columnPopup.changed
                    opacity: enabled ? 1 : 0.4
                    onClicked: columnPopup.apply()
                }
                PopupButton {
                    id: closeButton
                    text: "Close"
                    primary: !columnPopup.changed
                    onClicked: columnPopup.close()
                }
            }
        }
    }

    // What was filtered belongs to the file it was filtered in.
    Connections {
        target: file
        function onFilePathChanged() {
            win.filters = ({});
            win.goodFilters = ({});
            win.filterRev++;
            win.sortLog = [];
            win.undoDepth = file.undoMark();
            win.editCount = file.editCount();
            win.sortRev++;
        }
    }

    // A note pinned from the right-click menu: it stays where it was put, over
    // the sheet, until its cross is pressed.
    Popup {
        id: notePin
        parent: Overlay.overlay
        property string target: ""
        width: win.fontSize * 24
        padding: 6
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        onAboutToHide: pinCard.finish()
        onOpened: if (win.noteTextFor(target).length === 0) pinCard.source = true
        onClosed: grid.forceActiveFocus()
        background: Rectangle { color: win.pageColor; border.color: win.lineColor; radius: 4 }
        contentItem: Item {
            implicitHeight: pinCard.implicitHeight
            NoteCard {
                id: pinCard
                width: parent.width
                target: notePin.target
                closable: true
                noteText: win.noteTextFor(notePin.target)
                onKeep: function(t, text) { win.saveNote(t, text); }
                onClosed: notePin.close()
            }
        }
    }

    Menu {
        id: cellMenu
        // Lines picked one by one are copied, cleared or deleted, and
        // nothing else: the rest would act on only some of them.
        readonly property bool editable: !win.sheet.isConsts && !win.disjoint
        readonly property bool hasRows: !win.sheet.isConsts && win.sheet.nrows > 0
        readonly property int rowCount: win.disjoint && win.extraRows ? win.lineCount() : win.selBottom - win.selTop + 1
        readonly property int columnCount: win.disjoint && !win.extraRows ? win.lineCount() : win.selRight - win.selLeft + 1
        // Which of its sections fit what is selected: whole rows or whole
        // columns. Cells are neither.
        readonly property bool rows: win.selKind === "row"
        readonly property bool columns: win.selKind === "column"
        readonly property bool whole: win.selKind === "all"
        onAboutToShow: if (whole) win.lookAtSheet(win.tab)
        // An entry may have opened a dialog, which keeps the keyboard.
        onClosed: {
            if (promptDialog.visible)
                promptDialog.takeFocus();
            else if (!typePopup.visible && !unitPopup.visible && !formatPopup.visible && !columnPopup.visible)
                grid.forceActiveFocus();
        }
        // Close set, to fit a long menu on a small window.
        topPadding: 4
        bottomPadding: 4
        width: Math.round(win.fontSize * 15)

        MenuEntry {
            text: "Cut"
            visible: !win.sheet.isConsts
            enabled: (cellMenu.hasRows || win.grabKind.length > 0) && !win.formulaCell && !win.disjoint
            onTriggered: win.cutSelection()
        }
        MenuEntry { text: "Copy"; visible: !win.sheet.isConsts; enabled: win.sheet.nrows > 0; onTriggered: win.copySelection() }
        MenuEntry {
            text: "Paste"
            visible: !win.sheet.isConsts
            // Only while something copied or cut is waiting to go down.
            enabled: ((win.sheet.nrows > 0 && win.canPaste) || win.grabbedHere) && win.pasteFits && !win.disjoint
            onTriggered: win.pasteSelection()
        }
        MenuEntry {
            // One cell copied is one value.
            text: win.marked !== null && win.marked.top === win.marked.bottom
                && win.marked.left === win.marked.right ? "Paste value" : "Paste values"
            visible: !win.sheet.isConsts
            enabled: cellMenu.hasRows && win.canPasteValues && !win.disjoint
            onTriggered: win.pasteValues()
        }
        MenuEntry { text: "Paste references"; visible: !win.sheet.isConsts; enabled: cellMenu.hasRows && win.canPasteReference && !win.disjoint; onTriggered: win.pasteReference() }
        MenuEntry { text: "Paste transposed"; visible: !win.sheet.isConsts && !cellMenu.columns; enabled: cellMenu.hasRows && win.canTranspose && !win.disjoint; onTriggered: win.pasteTransposed() }
        // Whole columns take no transposed paste: they take the type, unit and
        // format of the columns copied instead.
        MenuEntry { text: "Paste format"; visible: !win.sheet.isConsts && cellMenu.columns; enabled: win.canPasteFormat && !win.disjoint; onTriggered: win.pasteFormat() }
        MenuEntry { text: "Note\u2026"; visible: !win.sheet.isConsts; enabled: win.selectionNoteTarget() !== null; onTriggered: win.pinNote() }
        // A calculated column is its formula: there is nothing in it to clear.
        MenuEntry {
            text: "Clear"
            visible: !win.sheet.isConsts
            enabled: cellMenu.hasRows && !win.formulaCell && !(cellMenu.columns && win.anyComputed())
            onTriggered: win.clearSelection()
        }
        MenuEntry {
            text: "Delete constant"
            visible: win.sheet.isConsts
            enabled: visible && win.sheet.nrows > 0
            onTriggered: win.deleteConstant()
        }
        // Delete, for what is selected as a whole.
        MenuRule { visible: cellMenu.rows }
        MenuEntry {
            text: cellMenu.rowCount > 1 ? "Delete " + cellMenu.rowCount + " rows" : "Delete row"
            visible: cellMenu.rows
            enabled: visible && cellMenu.hasRows
            onTriggered: win.deleteRows()
        }
        // The sheet, when the whole of it is selected: the entries of its
        // tab's menu, in the same order.
        MenuRule { visible: cellMenu.whole }
        SheetEntry { act: "insert"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "copy"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "paste"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "duplicate"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "rename"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "copyIn"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "delete"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "deleteAll"; at: win.tab; shown: cellMenu.whole }
        SheetEntry { act: "general"; at: win.tab; shown: cellMenu.whole }
        MenuRule { visible: cellMenu.whole && win.sheetEntryShown("rule", win.tab) }
        SheetEntry { act: "window"; at: win.tab; shown: cellMenu.whole }
        // Rows, when whole rows are selected.
        MenuEntry {
            text: win.rowsOnHand !== null ? "Insert cells above"
                : cellMenu.rowCount > 1 ? "Insert " + cellMenu.rowCount + " rows above" : "Insert row above"
            visible: cellMenu.rows
            enabled: visible && cellMenu.editable
            onTriggered: win.insertRowsHere(false, cellMenu.rowCount)
        }
        MenuEntry {
            text: win.rowsOnHand !== null ? "Insert cells below"
                : cellMenu.rowCount > 1 ? "Insert " + cellMenu.rowCount + " rows below" : "Insert row below"
            visible: cellMenu.rows
            enabled: visible && cellMenu.editable
            onTriggered: win.insertRowsHere(true, cellMenu.rowCount)
        }
        MenuEntry {
            text: "Insert rows…"
            visible: cellMenu.rows
            enabled: visible && cellMenu.editable
            onTriggered: promptDialog.ask("rows")
        }
        // Columns, when whole columns are selected. A column added
        // from the footer goes at the end.
        MenuRule { visible: cellMenu.columns || (win.sheet.isConsts && win.allFormattable()) }
        // The filter box from the column's header, for the one column.
        MenuEntry {
            text: "Apply filter\u2026"
            visible: cellMenu.columns && !win.sheet.isConsts
            enabled: visible && cellMenu.editable && win.selLeft === win.selRight
                && win.sheet.columns.length > 0 && !win.hasBlocks
            onTriggered: {
                var head = headCells.itemAt(win.selLeft);
                if (head)
                    columnPopup.openFor(win.selLeft, head);
            }
        }
        MenuEntry {
            text: "Set type\u2026"
            visible: cellMenu.columns && !win.sheet.isConsts
            enabled: visible && (cellMenu.editable || win.disjoint) && win.sheet.columns.length > 0
            onTriggered: win.pickFor(typePopup)
        }
        MenuEntry {
            text: "Set unit\u2026"
            visible: cellMenu.columns && !win.sheet.isConsts
            enabled: visible && (cellMenu.editable || win.disjoint) && win.sheet.columns.length > 0 && win.unitOpen()
            onTriggered: win.pickFor(unitPopup)
        }
        MenuEntry {
            text: "Set format\u2026"
            // The constants have no whole columns to select, but their Value
            // column takes a format: it is offered with a Value cell.
            visible: cellMenu.columns || (win.sheet.isConsts && win.allFormattable())
            enabled: visible && (cellMenu.editable || win.disjoint || win.sheet.isConsts) && win.sheet.columns.length > 0
                && (win.sheet.isConsts ? win.allFormattable() : true)
            onTriggered: win.pickFor(formatPopup)
        }
        // The three above in one, with the type and unit the columns have.
        MenuEntry {
            // Where every column picked is declared, it takes that off again,
            // and the format with it.
            readonly property bool fixed: cellMenu.columns && !win.sheet.isConsts && win.sheet.columns.length > 0
                && win.selCols().every(function(c) { return win.sheet.columns[c] && win.sheet.columns[c].declared; })
            text: fixed ? "Clear type" : "Fix type"
            visible: cellMenu.columns && !win.sheet.isConsts
            enabled: visible && (cellMenu.editable || win.disjoint) && win.sheet.columns.length > 0
            onTriggered: fixed ? win.setColumnTypes("") : win.setColumnsGeneral()
        }
        // The columns' own entries, below the Set ones; Change to formula is last.
        MenuRule { visible: cellMenu.columns || (win.sheet.isConsts && win.allFormattable()) }
        MenuEntry {
            text: win.colsOnHand !== null ? "Insert cells before"
                : cellMenu.columnCount > 1 ? "Insert " + cellMenu.columnCount + " columns before" : "Insert column before"
            visible: cellMenu.columns
            enabled: visible && cellMenu.editable
            onTriggered: win.insertColumnsHere(false)
        }
        MenuEntry {
            text: win.colsOnHand !== null ? "Insert cells after"
                : cellMenu.columnCount > 1 ? "Insert " + cellMenu.columnCount + " columns after" : "Insert column after"
            visible: cellMenu.columns
            enabled: visible && cellMenu.editable
            onTriggered: win.insertColumnsHere(true)
        }
        // A sheet still in letters: a number of columns, named on from the
        // last, at the end so that the letters stay in order.
        MenuEntry {
            text: "Insert columns\u2026"
            visible: cellMenu.columns && win.letterSheet
            enabled: visible && cellMenu.editable && win.sheet.columns.length < win.maxLetterColumns
            onTriggered: promptDialog.ask("columns")
        }
        MenuEntry {
            text: "Rename column"
            visible: cellMenu.columns
            enabled: visible && cellMenu.editable && win.selLeft === win.selRight && win.sheet.columns.length > 0
            onTriggered: promptDialog.ask("rename")
        }
        MenuEntry {
            text: cellMenu.columnCount > 1 ? "Delete " + cellMenu.columnCount + " columns" : "Delete column"
            visible: cellMenu.columns
            enabled: visible && !win.sheet.isConsts && win.sheet.columns.length > 1
            onTriggered: win.deleteColumns()
        }
        MenuEntry {
            text: "Change to formula\u2026"
            visible: cellMenu.columns
            enabled: visible && cellMenu.editable && win.selLeft === win.selRight
                && !!win.sheet.columns[win.selLeft] && !win.sheet.columns[win.selLeft].computed
                && !win.sheet.view && (win.sheet.why || "").length === 0
            onTriggered: promptDialog.ask("setFormula")
        }
    }

    // A list to pick from, in a box beside the column's head, as the filter box
    // is: a handle to drag it by, a search field that narrows the list as it is
    // typed into and that Tab completes, Up and Down to move, Enter to take
    // the one marked, Esc to close. A click marks an entry, and Apply, Enter or
    // a double click takes it and stays open, to try another; Close, Esc, or a
    // click elsewhere, leaves what was last applied. Entries may be filed in groups, each with a
    // heading that opens and closes it; a search shows every group's matches.
    // `provider(text)` gives the entries for what is typed, `{spec, label,
    // hint, group, complete}` in order, and `fault` a message to show;
    // `picked(spec)` says which was taken.
    component PickerPopup: Popup {
        id: picker
        property string placeholder: ""
        // What the columns have now: ticked, and the list starts at it.
        property string current: ""
        property var provider: function(text) { return []; }
        // What the columns have now, as `current` is: given by the picker that
        // uses this, so that an undo or redo, made while the box is open,
        // moves the tick to what it brought back.
        property var now: function() { return ""; }
        // The entry that stands for what the columns have, where it is not
        // itself an entry: `B` for `GiB`. It is ticked, the list opens at it,
        // and it is not a change to take it.
        property var tickFor: function(spec) { return spec; }
        readonly property string tick: tickFor(current)
        // Where the columns declare nothing but have a type of their cells:
        // that entry is where the list opens and the mark starts, ready for
        // Apply to declare it. Not ticked, as it is not yet what they have.
        property string inferred: ""
        readonly property string start: tick.length > 0 ? tick : inferred
        // Has something been marked, or typed, since the box opened?
        property bool touched: false
        property string fault: ""
        // What is wrong with what is typed, for the provider to say; shown
        // where nothing in the list matches.
        property string problem: ""
        // A line of what is set now, under the search box, where there is
        // something to say: `Mass[mg]`.
        property string note: ""
        // A button to take back what the box sets, `Clear type`: its label, and
        // whether there is anything to clear. It stays open, as Apply does.
        property string clearText: ""
        // Said under the box when nothing in the list matches what is typed.
        property bool saysNothingMatches: true
        property bool clearable: false
        signal cleared()
        // A box with its own help, from a button beside Apply: the prefixes.
        property bool helpable: false
        signal helpAsked()
        // A Next button, to carry on to the following Set panel: `type` or
        // `unit`, the panel this is. Empty for none.
        property string nextFrom: ""
        // Buttons under the search box, one for each sector, `Metric`, `Non-Metric`, `All Units` and `Currency`, for
        // a list that has units of other systems in it: which to show.
        // The sector shown, `metric` (the default), `other` (non-metric),
        // `currency` or `all`; only the buttons change it, and a search is
        // of the sector that is shown.
        property bool systems: false
        property string sector: "metric"
        // What the last Apply was refused for, where it can be: shown under
        // the list until something else is typed or taken.
        property string error: ""
        // How much taller than usual the list has been stretched, by the handle
        // at the bottom edge.
        property real stretch: 0
        property var entries: []
        // Headings that are closed.
        property var closed: ({})
        property var rows: []
        // The column whose head is marked while the box is open.
        property int col: 0
        signal picked(string spec)
        // How much taller than usual the box is.
        property real taller: 1
        // Rows the list is at least as tall as, though it holds fewer.
        property int minRows: 0
        padding: 6
        width: win.setPopupWidth
        closePolicy: Popup.CloseOnEscape
        onClosed: win.metaClosed()
        // The cursor is in the text box once the box is up.
        onOpened: Qt.callLater(focusField)
        function focusField() { search.forceActiveFocus(); }

        Connections {
            target: win
            // Not read at once: what the sheet is made of is worked out from the
            // snapshot as it changes, and reading it in the middle of that is
            // a loop and a stale answer. A moment later it is what it became.
            function onSnapChanged() {
                if (!picker.visible)
                    return;
                Qt.callLater(function() {
                    if (!picker.visible)
                        return;
                    var n = picker.now();
                    if (n !== picker.current) {
                        picker.current = n;
                        picker.refresh(true);
                    }
                });
            }
        }

        function groupOf(spec) {
            for (var i = 0; i < entries.length; i++) {
                if (entries[i].spec === spec)
                    return entries[i].group || "";
            }
            return "";
        }
        // Rebuild the list. With `keep`, as when a group opens or closes or
        // something is applied, the entry or heading marked stays marked and the
        // list stays where it is scrolled to; otherwise, as when something is
        // typed, the mark goes to the entry the columns have, or the first.
        function refresh(keep) {
            var marked = null;
            var at0 = listView.currentIndex;
            if (keep && at0 >= 0 && at0 < rows.length)
                marked = rows[at0].header ? "h:" + rows[at0].group : "s:" + rows[at0].spec;
            var scrolled = listView.contentY;
            var want = search.text.trim().toLowerCase();
            problem = "";
            if (!keep)
                error = "";
            var all = provider(search.text.trim());
            function inSector(which) {
                return all.filter(function(e) {
                    if (systems && which !== "all" && e.sector !== which)
                        return false;
                    // Money is a sector of its own, its buttons; `All Units` is the
                    // units of measure, and a search that names a currency finds it.
                    if (systems && which === "all" && e.sector === "currency" && want.length === 0 && !e.keep)
                        return false;
                    return want.length === 0 || e.keep
                        || e.label.toLowerCase().indexOf(want) >= 0
                        || (e.hint || "").toLowerCase().indexOf(want) >= 0;
                });
            }
            var shown = inSector(sector);
            // Nothing in the sector shown, but something in another: the search
            // goes on to `All Units`, so that it can be found and applied.
            if (systems && want.length > 0 && shown.length === 0 && sector !== "all") {
                var elsewhere = inSector("all");
                if (elsewhere.length > 0) {
                    sector = "all";
                    shown = elsewhere;
                }
            }
            entries = shown;
            var list = [], last = null;
            for (var i = 0; i < shown.length; i++) {
                var e = shown[i];
                if (e.group && e.group !== last) {
                    var n = shown.filter(function(x) { return x.group === e.group; }).length;
                    list.push({header: true, group: e.group, count: n});
                }
                last = e.group || null;
                if (!e.group || want.length > 0 || !closed[e.group])
                    list.push(e);
            }
            rows = list;
            var at = -1;
            if (marked !== null)
                for (var m = 0; m < list.length; m++) {
                    if ((list[m].header ? "h:" + list[m].group : "s:" + list[m].spec) === marked) {
                        at = m;
                        break;
                    }
                }
            for (var j = 0; at < 0 && j < list.length; j++) {
                if (!list[j].header && list[j].spec === start) {
                    at = j;
                    break;
                }
            }
            if (at < 0)
                for (var k = 0; k < list.length; k++) {
                    if (!list[k].header) {
                        at = k;
                        break;
                    }
                }
            listView.currentIndex = at;
            // The list is laid out afresh a moment later; where it was
            // scrolled to is put back then, not left to jump to the mark.
            if (keep)
                Qt.callLater(function() {
                    listView.contentY = Math.max(0, Math.min(scrolled,
                        listView.contentHeight - listView.height));
                });
            fault = list.length === 0 && want.length > 0 ? problem : "";
        }
        function focusSearch() {
            search.forceActiveFocus();
        }
        // Start with `text` in the search box, selected, so that typing
        // replaces it.
        function seed(text) {
            search.text = text;
            search.selectAll();
        }
        // The groups of the list, in order.
        function groups() {
            var names = [];
            for (var i = 0; i < entries.length; i++) {
                var g = entries[i].group;
                if (g && names.indexOf(g) < 0)
                    names.push(g);
            }
            return names;
        }
        // Is every group closed?
        readonly property bool allClosed: {
            var names = groups();
            return names.length > 0 && names.every(function(g) { return !!closed[g]; });
        }
        // The caret beside the search box: close every group, or, where all
        // are closed, open every one.
        function toggleAll() {
            var shut = !allClosed;
            var c = {};
            groups().forEach(function(g) { c[g] = shut; });
            closed = c;
            refresh(true);
        }
        // Open (`shut` false) or close the group the mark is on, from the
        // keyboard: Right opens a heading, Left closes it, and Left on an entry
        // goes up to its heading. Only while nothing is typed, as the carets
        // are not shown while searching. False where it did nothing, and the
        // key is then the text box's own.
        function fold(shut) {
            var i = listView.currentIndex;
            if (search.text.trim().length > 0 || i < 0 || i >= rows.length)
                return false;
            if (!rows[i].header) {
                if (!shut)
                    return false;
                for (var j = i - 1; j >= 0; j--) {
                    if (rows[j].header) {
                        listView.currentIndex = j;
                        return true;
                    }
                }
                return false;
            }
            if (!!closed[rows[i].group] === shut)
                return false;
            take(i);
            return true;
        }
        // Close every group, or open every one.
        function setAll(shut) {
            var c = {};
            groups().forEach(function(g) { c[g] = shut; });
            closed = c;
            refresh(true);
        }
        // The heading of a group of the list, or the entry marked, is taken.
        function take(index) {
            if (index < 0 || index >= rows.length)
                return;
            var row = rows[index];
            if (row.header) {
                var c = {};
                for (var name in closed)
                    c[name] = closed[name];
                c[row.group] = !closed[row.group];
                closed = c;
                // The heading taken is the one marked, wherever the mark was.
                listView.currentIndex = index;
                refresh(true);
                search.forceActiveFocus();
                return;
            }
            // An entry is only marked: Apply takes it.
            touched = true;
            listView.currentIndex = index;
            search.forceActiveFocus();
        }
        // The entry marked, if it is one and is not what the columns have.
        readonly property var marked: listView.currentIndex >= 0 && listView.currentIndex < rows.length
            && !rows[listView.currentIndex].header ? rows[listView.currentIndex] : null
        // Just cleared: what is marked is not a change to take until something is
        // touched, so that Apply stays dark and Enter closes.
        property bool settled: false
        onTouchedChanged: if (touched) settled = false
        readonly property bool changed: marked !== null && marked.spec !== current
            && (touched || marked.spec !== tick) && !settled
        // Take the entry marked, and stay open to try another.
        function apply() {
            if (!changed)
                return;
            var spec = marked.spec;
            current = spec;
            touched = false;
            picked(spec);
            refresh(true);
        }
        // Enter: a heading opens or closes; an entry is applied; with the
        // one the columns have marked already, close.
        function submit() {
            var index = listView.currentIndex;
            if (index >= 0 && index < rows.length && rows[index].header)
                take(index);
            else if (changed)
                apply();
            else if (nextFrom.length > 0)
                next();
            else
                close();
        }
        // The Next button: applies what is marked first, and stays if refused.
        function next() {
            if (changed)
                apply();
            if (error.length === 0)
                win.nextMeta(nextFrom);
        }
        // Complete what is typed: as far as the entries that begin with it
        // agree, then to the one marked.
        function complete() {
            var typed = search.text.trim();
            var items = entries.filter(function(e) { return !e.keep; });
            var begins = items.filter(function(e) {
                return (e.complete || e.label).toLowerCase().indexOf(typed.toLowerCase()) === 0;
            });
            var pool = begins.length > 0 ? begins : [];
            if (pool.length > 0) {
                var base = pool[0].complete || pool[0].label;
                var common = base.length;
                for (var i = 1; i < pool.length; i++) {
                    var other = pool[i].complete || pool[i].label;
                    var k = 0;
                    while (k < common && k < other.length
                           && other[k].toLowerCase() === base[k].toLowerCase())
                        k++;
                    common = k;
                }
                if (common > typed.length) {
                    search.text = base.substring(0, common);
                    search.cursorPosition = search.text.length;
                    return;
                }
            }
            var row = listView.currentIndex >= 0 ? rows[listView.currentIndex] : null;
            if (row && !row.header) {
                search.text = row.complete || row.label;
                search.cursorPosition = search.text.length;
            }
        }
        // Beside the column's head, as the filter box is, lapping a little over
        // its right edge, or to its left where there is no room on the right.
        function openFor(c, item, haveCurrent, open0) {
            col = c;
            parent = item;
            current = haveCurrent;
            // Every group closed but one: the group that has the type or unit
            // the columns have or are inferred to have, else the first. This is
            // so for every box of groups with carets; `open0` is no longer
            // asked, whatever a box offers.
            var c0 = {};
            var all = provider("");
            var names = all.map(function(e) { return e.group || ""; });
            for (var i = 0; i < names.length; i++) {
                if (names[i])
                    c0[names[i]] = true;
            }
            var g = "";
            for (var m = 0; m < all.length && !g; m++) {
                if (all[m].spec === start)
                    g = all[m].group || "";
            }
            if (!g) {
                for (var k = 0; k < names.length && !g; k++)
                    g = names[k];
            }
            if (g)
                c0[g] = false;
            closed = c0;
            search.text = "";
            refresh();
            win.placeBeside(picker, item);
            touched = false;
            settled = false;
            open();
            search.forceActiveFocus();
            listView.positionViewAtIndex(Math.max(0, listView.currentIndex), ListView.Center);
        }

        background: Rectangle {
            color: win.overColor
            border.color: win.lineColor
            radius: 3
        }
        contentItem: ColumnLayout {
            // Tab goes round these, the text box and then the buttons.
            function ring() { return [search, pickClear, pickHelp, pickApply, pickNext, pickClose]; }
            // F4 goes on to the next Set panel. The window's shortcut does not reach
            // here while a box has the keyboard, so the key is taken as it comes up
            // from the control that has it.
            Keys.onPressed: function(event) {
                if (event.key === Qt.Key_F4) {
                    event.accepted = true;
                    win.cycleMeta((event.modifiers & Qt.ShiftModifier) ? -1 : 1);
                }
            }
            spacing: 4
            // A handle to drag the box by, out of the way of the cells.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.captionSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.captionSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: grip.containsMouse || grip.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: grip
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                    property real fromX: 0
                    property real fromY: 0
                    onPressed: function(mouse) {
                        fromX = mouse.x;
                        fromY = mouse.y;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        picker.x += mouse.x - fromX;
                        picker.y += mouse.y - fromY;
                    }
                }
            }
            RowLayout {
              Layout.fillWidth: true
              spacing: 4
              // The master caret: closes all the groups, or opens them all.
              Rectangle {
                visible: picker.groups().length > 0
                implicitWidth: Math.round(win.fontSize * 1.9)
                implicitHeight: Math.round(win.fontSize * 1.9)
                radius: 2
                color: caretArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08) : "transparent"
                border.color: win.lineColor
                Text {
                    anchors.centerIn: parent
                    text: picker.allClosed ? "\u25b8" : "\u25be"
                    color: win.textColor
                    font.family: win.font.family
                    font.pixelSize: win.fontSize
                }
                MouseArea {
                    id: caretArea
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: {
                        picker.toggleAll();
                        search.forceActiveFocus();
                    }
                }
              }
              Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.fontSize * 2.1)
                color: "transparent"
                radius: 2
                border.color: picker.fault.length > 0 ? win.errorColor
                    : search.activeFocus ? win.accentColor : win.lineColor
                TextInput {
                    id: search
                    anchors.fill: parent
                    anchors.leftMargin: 6
                    anchors.rightMargin: 6
                    verticalAlignment: TextInput.AlignVCenter
                    clip: true
                    color: win.textColor
                    selectionColor: win.selectionFill
                    selectByMouse: true
                    font.family: win.monoFamily
                    font.pixelSize: win.fontSize
                    onTextChanged: {
                        picker.touched = true;
                        picker.refresh();
                    }
                    // Undo and redo are the document's, for what was just
                    // applied, without waiting for the box to close: while
                    // nothing is typed there is no typing of its own to undo.
                    function historyKey(event) {
                        if (search.text !== "")
                            return "";
                        if (event.matches(StandardKey.Undo))
                            return "undo";
                        if (event.matches(StandardKey.Redo)
                                || ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_Y))
                            return "redo";
                        return "";
                    }
                    Keys.onShortcutOverride: function(event) {
                        if (historyKey(event).length > 0)
                            event.accepted = true;
                    }
                    Keys.onPressed: function(event) {
                        // Ctrl+Up closes every group, Ctrl+Down opens them all.
                        if ((event.modifiers & Qt.ControlModifier) && search.text.trim().length === 0
                                && (event.key === Qt.Key_Up || event.key === Qt.Key_Down)) {
                            event.accepted = true;
                            picker.setAll(event.key === Qt.Key_Up);
                            return;
                        }
                        var which = historyKey(event);
                        if (which.length === 0)
                            return;
                        event.accepted = true;
                        if (which === "undo")
                            file.undo();
                        else
                            file.redo();
                    }
                    Keys.onRightPressed: function(event) { event.accepted = picker.fold(false); }
                    Keys.onLeftPressed: function(event) { event.accepted = picker.fold(true); }
                    // Up and Down pass over the headings of closed groups only
                    // by opening them: they are entries of the list too.
                    // Down past the last entry goes on to the buttons, as in the
                    // filter box: Apply where there is something to apply, then Close.
                    Keys.onDownPressed: {
                        picker.touched = true;
                        if (listView.currentIndex < listView.count - 1)
                            listView.currentIndex++;
                        else if (pickApply.enabled)
                            pickApply.forceActiveFocus();
                        else if (pickNext.visible)
                            pickNext.forceActiveFocus();
                        else
                            pickClose.forceActiveFocus();
                    }
                    Keys.onUpPressed: {
                        picker.touched = true;
                        listView.currentIndex = Math.max(0, listView.currentIndex - 1);
                    }
                    Keys.onReturnPressed: picker.submit()
                    Keys.onEnterPressed: picker.submit()
                    activeFocusOnTab: true
                    // Tab goes round the box: the buttons and back.
                    Keys.onTabPressed: function(event) { event.accepted = win.cycle(search, 1); }
                    Keys.onBacktabPressed: function(event) { event.accepted = win.cycle(search, -1); }
                    Text {
                        anchors.fill: parent
                        verticalAlignment: Text.AlignVCenter
                        visible: search.text.length === 0
                        text: picker.placeholder
                        color: win.mutedColor
                        font: search.font
                    }
                }
              }
            }
            RowLayout {
                visible: picker.systems
                Layout.fillWidth: true
                spacing: 6
                Item { Layout.fillWidth: true }
                Repeater {
                    model: [{label: "Metric", sector: "metric"}, {label: "Non-Metric", sector: "other"},
                        {label: "All Units", sector: "all"}, {label: "Currency", sector: "currency"}]
                    delegate: Rectangle {
                        required property var modelData
                        readonly property bool on: picker.sector === modelData.sector
                        implicitWidth: sysLabel.implicitWidth + 12
                        implicitHeight: Math.round(win.fontSize * 1.8)
                        radius: 3
                        color: on ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.18)
                            : sysArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08) : "transparent"
                        border.color: on ? win.accentColor : win.lineColor
                        Text {
                            id: sysLabel
                            anchors.centerIn: parent
                            text: parent.modelData.label
                            color: win.textColor
                            font.family: win.font.family
                            font.pixelSize: win.smallSize
                        }
                        MouseArea {
                            id: sysArea
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                picker.sector = parent.modelData.sector;
                                picker.refresh(true);
                                search.forceActiveFocus();
                            }
                        }
                    }
                }
            }
            SelectText {
                visible: picker.note.length > 0
                Layout.fillWidth: true
                Layout.maximumWidth: picker.availableWidth
                clip: true
                text: "Set: " + picker.note
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            ListView {
                id: listView
                Layout.fillWidth: true
                // The list as tall as it is, up to the usual height; the handle then
                // stretches the box past that, to room beyond what it holds.
                Layout.preferredHeight: Math.max(Math.round(win.fontSize * 5), Math.min(
                    Math.min(Math.max(contentHeight, Math.round(win.fontSize * 1.9 * picker.minRows)), Math.round(win.fontSize * 22 * picker.taller)) + picker.stretch,
                    Math.round(win.height * 0.9), win.roomFor(listView, picker.y, Math.round(win.fontSize * 7))))
                clip: true
                model: picker.rows
                boundsBehavior: Flickable.StopAtBounds
                currentIndex: -1
                delegate: Rectangle {
                    id: row
                    required property int index
                    required property var modelData
                    readonly property bool head: !!modelData.header
                    readonly property bool ticked: !head && picker.tick === modelData.spec
                    width: ListView.view.width
                    height: Math.round(win.fontSize * 1.9)
                    radius: 3
                    color: ListView.isCurrentItem
                        ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
                        : rowArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08)
                        : "transparent"
                    SelectText {
                        id: rowName
                        anchors.verticalCenter: parent.verticalCenter
                        x: row.head ? 4 : 8 + (modelData.group ? Math.round(win.fontSize * 1.2) : 0)
                        width: row.width - x - (hint.visible ? hint.implicitWidth + 12 : 8) - (row.ticked ? tickMark.width + 4 : 0)
                        clip: true
                        text: row.head
                            ? (picker.closed[modelData.group] && search.text.trim().length === 0 ? "▸ " : "▾ ")
                                + modelData.group + "  (" + modelData.count + ")"
                            : modelData.label
                        color: row.head ? win.mutedColor : win.textColor
                        font.family: win.font.family
                        font.features: win.font.features
                        font.pixelSize: win.fontSize
                        font.bold: row.head
                    }
                    // The tick sits at the right edge, so the name stays where it is.
                    Text {
                        id: tickMark
                        visible: row.ticked
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: parent.right
                        anchors.rightMargin: 8
                        text: "✓"
                        color: win.textColor
                        font.family: win.font.family
                        font.pixelSize: win.fontSize
                    }
                    SelectText {
                        id: hint
                        visible: !row.head && !!modelData.hint
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.right: row.ticked ? tickMark.left : parent.right
                        anchors.rightMargin: row.ticked ? 4 : 8
                        text: modelData.hint || ""
                        color: win.mutedColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                    }
                    RowSelect {
                        id: rowArea
                        anchors.fill: parent
                        texts: [rowName, hint]
                        onPicked: picker.take(row.index)
                        onChosen: {
                            picker.take(row.index);
                            if (!row.head)
                                picker.apply();
                        }
                    }
                }
                ScrollBar.vertical: ScrollBar {}
            }
            SelectText {
                visible: picker.error.length > 0
                Layout.fillWidth: true
                Layout.maximumWidth: picker.availableWidth
                wrapMode: TextEdit.Wrap
                text: picker.error
                color: win.errorColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            SelectText {
                // A fault shows as the box turning red, not as words while
                // it is typed, as in the filter box.
                visible: picker.saysNothingMatches && picker.rows.length === 0 && picker.fault.length === 0
                Layout.fillWidth: true
                Layout.maximumWidth: picker.availableWidth
                wrapMode: TextEdit.Wrap
                text: "Nothing matches"
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 2
                spacing: 6
                PopupButton {
                    id: pickClear
                    text: picker.clearText
                    visible: picker.clearText.length > 0
                    enabled: picker.clearable
                    opacity: enabled ? 1 : 0.4
                    onClicked: {
                        picker.cleared();
                        picker.touched = false;
                        picker.settled = true;
                        search.forceActiveFocus();
                    }
                }
                PopupButton {
                    id: pickHelp
                    text: "Prefixes"
                    visible: picker.helpable
                    muted: true
                    onClicked: picker.helpAsked()
                }
                Item { Layout.fillWidth: true }
                // Lit while the entry marked is not what the columns have;
                // Close is the filled one otherwise.
                // The arrow keys visit the buttons as they do in the filter box:
                // Left and Right between them, Up back to the list.
                PopupButton {
                    id: pickApply
                    text: "Apply"
                    primary: picker.changed
                    enabled: picker.changed
                    opacity: enabled ? 1 : 0.4
                    onClicked: {
                        picker.apply();
                        search.forceActiveFocus();
                    }
                    Keys.onRightPressed: if (pickNext.visible) pickNext.forceActiveFocus(); else pickClose.forceActiveFocus()
                    Keys.onUpPressed: search.forceActiveFocus()
                }
                PopupButton {
                    id: pickNext
                    text: "Next"
                    visible: picker.nextFrom.length > 0
                    primary: !picker.changed
                    onClicked: picker.next()
                    Keys.onLeftPressed: if (pickApply.enabled) pickApply.forceActiveFocus()
                    Keys.onUpPressed: search.forceActiveFocus()
                }
                PopupButton {
                    id: pickClose
                    text: "Close"
                    visible: picker.nextFrom.length === 0
                    primary: !picker.changed
                    onClicked: picker.close()
                    Keys.onLeftPressed: if (pickApply.enabled) pickApply.forceActiveFocus()
                    Keys.onUpPressed: search.forceActiveFocus()
                }
            }
            // A handle on the bottom edge to stretch the box down by, as the
            // one at the top moves it.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.smallSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: stretchGrip.containsMouse || stretchGrip.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: stretchGrip
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.SizeVerCursor
                    property real fromY: 0
                    property real was: 0
                    onPressed: function(mouse) {
                        fromY = mapToItem(null, mouse.x, mouse.y).y;
                        was = picker.stretch;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        // Not past the bottom bar: what the list may be, less what it is.
                        var most = win.roomFor(listView, picker.y, Math.round(win.fontSize * 7))
                            - Math.min(listView.contentHeight, Math.round(win.fontSize * 22 * picker.taller));
                        picker.stretch = Math.min(Math.max(0, most), Math.max(-Math.round(win.fontSize * 12),
                            was + mapToItem(null, mouse.x, mouse.y).y - fromY));
                    }
                }
            }
        }
    }

    // The types a column may be declared as, from `Set type…`: the one it has
    // is ticked. A quantity is just `Quantity` here: its kind, `Mass` or
    // `Force`, comes from the unit chosen in `Set unit…`.
    PickerPopup {
        id: typePopup
        nextFrom: "type"
        taller: 1.5
        minRows: 16
        placeholder: "e.g. Decimal"
        clearText: "Clear type"
        clearable: win.anyDeclared()
        onCleared: win.setColumnTypes("")
        // Filed by what they hold; a type in the second place of a pair is a
        // narrower kind of the one above it. `Quantity` is just that here: its
        // kind, `Mass` or `Force`, is `Set unit…`'s.
        readonly property var typeGroups: [
            ["Numbers", [["Integer", false], ["Binary", true], ["Octal", true], ["Hex", true],
                ["Fraction", false], ["Decimal", false], ["Percent", true], ["Float", false],
                ["Scientific", false], ["Complex", false]]],
            ["Text", [["String", false], ["Email", true], ["Url", true], ["Uuid", true]]],
            ["Dates and times", [["Datetime", false], ["Date", true], ["Clock", true], ["Duration", true]]],
            ["Navigation", [["GPS", false], ["GPS_PointXYZ", true], ["GPS_PointXYZM", true]]],
            ["Other", [["Boolean", false], ["Quantity", false], ["Currency", false], ["Color", false]]]
        ]
        provider: function(text) {
            var out = [];
            typeGroups.forEach(function(g) {
                g[1].forEach(function(pair) {
                    out.push({spec: pair[0], label: (pair[1] ? "   " : "") + pair[0],
                        complete: pair[0], group: g[0]});
                });
            });
            // Text that matches no type turns the box red.
            var want = text.toLowerCase();
            if (want.length > 0 && !out.some(function(e) { return e.label.toLowerCase().indexOf(want) >= 0; }))
                typePopup.problem = "no such type";
            return out;
        }
        onPicked: function(spec) { win.setColumnTypes(spec); }
        // A kind of quantity, `Mass` or `Force`, is a `Quantity` here: its kind is
        // the unit's.
        now: function() {
            var spec = win.sharedSpec(true);
            var at = spec.indexOf("[");
            var type = at < 0 ? spec : spec.substring(0, at);
            // `Duration` and `Currency` are kinds of quantity with an entry of their own.
            return type !== "Duration" && type !== "Currency" && win.isQuantityType(type) ? "Quantity" : type;
        }
        function show(c, item) {
            // A type the cells gave, `Duration`, where none is declared: the
            // list opens at it, and only its group, with it marked.
            var found = now().length === 0 ? win.sharedSpec(false) : "";
            var at = found.indexOf("[");
            if (at >= 0)
                found = found.substring(0, at);
            at = found.indexOf("(");
            if (at >= 0)
                found = found.substring(0, at);
            inferred = found !== "Duration" && found !== "Currency" && win.isQuantityType(found) ? "Quantity" : found;
            openFor(c, item, now(), ["Numbers", "Text", "Dates and times", "Other"]);
        }
    }

    // The units, from `Set unit…`: any of them, for any column, whatever its
    // type, which then becomes the kind of quantity the unit is of (so a
    // type set before goes). A unit not listed, `mg` or `kN.m`, is taken as
    // it is typed once it is one.
    PickerPopup {
        id: unitPopup
        nextFrom: "unit"
        // A unit may be written in, `mm`, whether or not the list has it.
        saysNothingMatches: false
        clearText: "Clear unit"
        clearable: current.length > 0
        // A column of quantities with no unit: the type alone. The type
        // keeps the format it had, and the unit is in it, so that goes too.
        onCleared: {
            win.setColumnTypes("Quantity");
            win.setFormatOf("");
        }
        taller: 1.8
        systems: true
        helpable: true
        onHelpAsked: prefixHelp.openBeside(unitPopup)
        // The units in the list, for what stands for a prefixed one.
        property var known: ({})
        Component.onCompleted: {
            var lines = file.unitChoices().split("\n"), set = {};
            for (var i = 0; i < lines.length; i++) {
                var f = lines[i].split("\t");
                if (f.length >= 3)
                    set[f[1]] = true;
            }
            known = set;
        }
        // `GiB` is not in the list, `B` is: it is the one ticked, under its
        // heading, whichever prefix the column has.
        tickFor: function(unit) {
            if (unit.length === 0 || known[unit])
                return unit;
            var parts = file.unitParts(unit).split("\t");
            return parts.length >= 4 && known[parts[2]] ? parts[2] : unit;
        }
        // A click in the prefixes beside it is outside this box, and must not
        // close it.
        // Escape and Enter, with the prefixes open, are theirs: they close it,
        // and this one stays.
        closePolicy: prefixHelp.visible ? Popup.NoAutoClose : Popup.CloseOnEscape
        placeholder: "e.g. Data[MiB]"
        provider: function(text) {
            var out = [];
            var lines = file.unitChoices().split("\n");
            for (var i = 0; i < lines.length; i++) {
                var f = lines[i].split("\t");
                if (f.length < 3)
                    continue;
                out.push({spec: f[1], label: f[1], complete: f[1], hint: f[2], group: f[0], sector: f[3] === "other" ? "other" : f[3] === "currency" ? "currency" : "metric"});
            }
            // `Mass[kg]` or `kg`: the unit is what is taken.
            var open = text.indexOf("[");
            var typed = open > 0 && text.endsWith("]") ? text.substring(open + 1, text.length - 1) : text;
            // The unit the column has now, where the list has not got it (`mg`):
            // an entry of its own at the top, ticked.
            var now = unitPopup.tick;
            if (now.length > 0 && !out.some(function(e) { return e.spec === now; }))
                out.unshift({spec: now, label: now, hint: "set", complete: now});
            // `Mass[kg]` is the entry for `kg`, though that is not what the
            // list is searched for.
            if (typed !== text)
                out.forEach(function(e) { if (e.spec === typed) e.keep = true; });
            // A kind that does not go with its unit, `Temperature[kV]`, is a fault
            // even where the unit is in the list.
            if (typed !== text && file.unitProblem(text).length > 0) {
                unitPopup.problem = file.unitProblem(text);
                return [];
            }
            // `Mass[k` is not yet anything to fault: red waits for the `]`,
            // unless what is before the `[` is already not a kind, `Dat[`.
            if (open > 0 && !text.endsWith("]")) {
                if (file.unitProblem(text.substring(0, open) + "[]").indexOf("is not a type") >= 0)
                    unitPopup.problem = "not a type";
                return out;
            }
            if (text.length > 0 && !out.some(function(e) { return e.spec === typed; })) {
                var problem = file.unitProblem(text);
                // Offered as the type it makes, `Voltage[MV]`.
                if (problem.length === 0)
                    out.unshift({spec: typed, label: file.unitSpec(typed), keep: true});
                else
                    unitPopup.problem = problem;
            }
            return out;
        }
        onPicked: function(unit) { win.setColumnTypes(file.unitSpec(unit)); }
        now: function() {
            var spec = win.sharedSpec(true);
            var at = spec.indexOf("[");
            return at < 0 ? "" : spec.substring(at + 1, spec.length - 1);
        }
        function show(c, item) {
            var spec = win.sharedSpec(true);
            var at = spec.indexOf("[");
            // What the column has, taken apart: `type=Data; prefix=Gi
            // (gibi); unit=B (byte)`.
            note = "";
            if (at >= 0) {
                var unit = spec.substring(at + 1, spec.length - 1);
                var parts = file.unitParts(unit).split("\t");
                note = "type=" + spec.substring(0, at);
                if (parts.length >= 4) {
                    if (parts[0].length > 0)
                        note += "; prefix=" + parts[0] + " (" + parts[1] + ")";
                    note += "; unit=" + parts[2] + " (" + parts[3] + ")";
                } else
                    note += "; unit=" + unit;
            }
            // No unit declared: the one an inferred quantity is held in, `s` for a
            // `Duration`, is where the list opens, with it marked.
            inferred = "";
            // The inferred unit as the cells have it, `km` where the list
            // ticks `m`, for the search box.
            var expected = "";
            if (at < 0) {
                var seen = win.sharedSpec(false);
                var i0 = seen.indexOf("[");
                if (i0 >= 0) {
                    expected = seen.substring(i0 + 1, seen.length - 1);
                    inferred = tickFor(expected);
                } else if (win.isQuantityType(seen) && seen !== "Duration" && seen !== "Currency") {
                    // A `Quantity` with no unit: the one its cells are written in.
                    var first = win.sheet.columns[win.selCols()[0]];
                    expected = first && first.inferred ? first.inferred : "";
                    inferred = tickFor(expected);
                } else if (seen === "Duration")
                    inferred = "s";
                // Money held in the dollar, the unit of its kind.
                else if (seen === "Currency")
                    inferred = "USD";
                if (expected.length === 0)
                    expected = inferred;
            }
            // Opens on the sector of the unit the column has, or is inferred to
            // have, as `Non-Metric` for `ft` and `Currency` for `EUR`, else
            // for a column of money, the currency sector, else the metric one.
            var wanted = at >= 0 ? spec.substring(at + 1, spec.length - 1) : inferred;
            var found = provider("").filter(function(e) { return e.spec === wanted; });
            var kind = at >= 0 ? spec.substring(0, at) : win.sharedSpec(false);
            sector = found.length > 0 ? found[0].sector
                : kind.split("[")[0] === "Currency" ? "currency" : "metric";
            openFor(c, item, at < 0 ? "" : spec.substring(at + 1, spec.length - 1), ["SI Base"]);
            if (expected.length > 0)
                seed(expected);
        }
    }

    // A legend, beside the box it was opened from: what each part of a format
    // or of a filter writes, for the type of the column, in sections that apply to
    // some types and not others. `source()` gives its lines, `back()` says where the
    // keyboard goes when it closes.
    // Drag a help pane by its title: laid over the title text, it moves the
    // pane `box`, and keeps the title on the window. The pane goes back beside
    // its box the next time it is opened.
    component MoveHandle: MouseArea {
        id: handle
        required property var box
        cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
        property real fromX: 0
        property real fromY: 0
        property real wasX: 0
        property real wasY: 0
        onPressed: function(mouse) {
            var at = mapToItem(null, mouse.x, mouse.y);
            fromX = at.x;
            fromY = at.y;
            wasX = box.x;
            wasY = box.y;
        }
        onPositionChanged: function(mouse) {
            if (!pressed)
                return;
            var at = mapToItem(null, mouse.x, mouse.y);
            var origin = box.parent.mapToItem(null, 0, 0);
            var x = origin.x + wasX + at.x - fromX;
            var y = origin.y + wasY + at.y - fromY;
            x = Math.max(8, Math.min(x, win.width - box.width - 8));
            y = Math.max(0, Math.min(y, win.height - Math.round(win.fontSize * 3)));
            box.x = x - origin.x;
            box.y = y - origin.y;
        }
    }

    component LegendPopup: Popup {
        id: legend
        property string title: ""
        // How much taller than its usual height the list has been dragged.
        property real stretch: 0
        property var source: function() { return ""; }
        property var back: function() { grid.forceActiveFocus(); }
        // What the row that is a lone `;` opens, if anything.
        property var link: null
        // Always above the Set popups, whichever opened or was used last.
        z: 10
        padding: 8
        width: Math.min(Math.round(win.fontSize * 33.5), win.width - 16)
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        focus: true
        // The lines of the legend: `{title}` for a heading, else `{symbol, meaning, example}`.
        property var lines: []
        // The headings whose rows are folded away, by title.
        property var closed: ({})
        function toggle(title) {
            var next = Object.assign({}, closed);
            next[title] = !next[title];
            closed = next;
        }
        onOpened: {
            var rows = legend.source().split("\n");
            var out = [];
            var shut = {};
            var section = "";
            for (var i = 0; i < rows.length; i++) {
                var f = rows[i].split("\t");
                if (f[0] === "#") {
                    section = f[1];
                    shut[section] = f[2] === "closed";
                    out.push({title: section});
                } else if (f[0] === ":")
                    out.push({note: f[1], section: section});
                else if (f.length >= 3)
                    out.push({symbol: f[0], meaning: f[1], example: f[2], section: section});
            }
            closed = shut;
            lines = out;
            legendList.positionViewAtBeginning();
        }
        onClosed: legend.back()
        // Beside the box it came from, to its right where there is room.
        function openBeside(box) {
            parent = box.parent;
            var right = box.x + box.width + 6;
            var here = box.parent.mapToItem(null, right, 0).x;
            x = here + width <= win.width - 8 ? right : Math.max(-box.parent.mapToItem(null, 0, 0).x + 8, box.x - width - 6);
            y = box.y;
            open();
        }
        background: Rectangle {
            color: win.overColor
            border.color: win.lineColor
            radius: 3
        }
        contentItem: ColumnLayout {
            spacing: 4
            // Escape and Enter close it, and not the box it came from.
            focus: true
            Keys.onEscapePressed: legend.close()
            Keys.onReturnPressed: legend.close()
            Keys.onEnterPressed: legend.close()
            SelectText {
                Layout.fillWidth: true
                text: legend.title
                color: win.textColor
                font.family: win.font.family
                font.pixelSize: win.fontSize
                font.bold: true
                MoveHandle { anchors.fill: parent; box: legend }
            }
            ListView {
                id: legendList
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(Math.round(win.fontSize * 4), Math.min(
                    Math.min(contentHeight, Math.round(win.fontSize * 26)) + legend.stretch,
                    Math.round(win.height * 0.7), win.roomFor(legendList, legend.y, Math.round(win.fontSize * 7))))
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: legend.lines
                ScrollBar.vertical: ScrollBar {}
                // A heading; a note, wrapped across the panel; or a row of two lines:
                // the symbol and, at the right, its example, and under them what it
                // does, wrapped. So no column has to be wide enough for the longest.
                delegate: Item {
                    id: legendRow
                    required property var modelData
                    readonly property bool head: modelData.title !== undefined
                    readonly property bool note: modelData.note !== undefined
                    readonly property real room: width - 24
                    readonly property bool folded: !head && legend.closed[modelData.section] === true
                    width: ListView.view.width
                    visible: !folded
                    height: folded ? 0 : head ? Math.round(win.fontSize * 2.1)
                        : note ? noteText.implicitHeight + 8
                        : symbolText.implicitHeight + meaningText.implicitHeight + 8
                    SelectText {
                        visible: legendRow.head
                        anchors.left: parent.left
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 2
                        text: !legendRow.head ? ""
                            : (legend.closed[legendRow.modelData.title] ? "▸ " : "▾ ") + legendRow.modelData.title
                        color: win.accentColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                        font.bold: true
                    }
                    // A click on a heading folds or unfolds its section.
                    MouseArea {
                        anchors.fill: parent
                        enabled: legendRow.head
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: legend.toggle(legendRow.modelData.title)
                    }
                    SelectText {
                        id: noteText
                        visible: legendRow.note
                        anchors.left: parent.left
                        anchors.top: parent.top
                        anchors.topMargin: 2
                        width: legendRow.room
                        wrapMode: TextEdit.Wrap
                        // Text in backticks is code, in the accent color: the whole
                        // app is in the mono font, so the font cannot mark it.
                        textFormat: TextEdit.RichText
                        text: legendRow.note ? legendRow.modelData.note
                            .replace(/&/g, "&amp;").replace(/</g, "&lt;")
                            .replace(/`([^`]*)`/g, "<span style=\"color:" + win.accentColor + "\">$1</span>") : ""
                        color: win.textColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                    }
                    SelectText {
                        id: symbolText
                        visible: !legendRow.head && !legendRow.note
                        anchors.left: parent.left
                        anchors.top: parent.top
                        anchors.topMargin: 2
                        width: Math.min(implicitWidth, legendRow.room)
                        clip: true
                        text: visible ? legendRow.modelData.symbol : ""
                        color: win.textColor
                        font.family: win.monoFamily
                        font.pixelSize: win.smallSize
                    }
                    SelectText {
                        visible: symbolText.visible
                        anchors.right: parent.right
                        anchors.rightMargin: 24
                        anchors.top: parent.top
                        anchors.topMargin: 2
                        width: Math.min(implicitWidth, legendRow.room - symbolText.width - 12)
                        clip: true
                        horizontalAlignment: TextEdit.AlignRight
                        text: visible ? legendRow.modelData.example : ""
                        color: win.mutedColor
                        font.family: win.monoFamily
                        font.pixelSize: win.smallSize
                    }
                    // The `;` row opens the scales, where the legend has them.
                    MouseArea {
                        anchors.fill: parent
                        enabled: !!legend.link && !legendRow.head && !legendRow.note && legendRow.modelData.symbol === ";"
                        cursorShape: enabled ? Qt.PointingHandCursor : Qt.ArrowCursor
                        onClicked: legend.link()
                    }
                    SelectText {
                        id: meaningText
                        visible: symbolText.visible
                        anchors.left: parent.left
                        anchors.top: symbolText.bottom
                        width: legendRow.room
                        wrapMode: TextEdit.Wrap
                        text: visible ? legendRow.modelData.meaning : ""
                        color: win.mutedColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                PopupButton {
                    text: "Close"
                    primary: true
                    onClicked: legend.close()
                }
            }
            // A handle on the bottom edge to stretch the list down by.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.smallSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: legendStretch.containsMouse || legendStretch.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: legendStretch
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.SizeVerCursor
                    property real fromY: 0
                    property real was: 0
                    onPressed: function(mouse) {
                        fromY = mapToItem(null, mouse.x, mouse.y).y;
                        was = legend.stretch;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        var most = win.roomFor(legendList, legend.y, Math.round(win.fontSize * 7))
                            - Math.min(legendList.contentHeight, Math.round(win.fontSize * 26));
                        legend.stretch = Math.min(Math.max(0, most), Math.max(-Math.round(win.fontSize * 6),
                            was + mapToItem(null, mouse.x, mouse.y).y - fromY));
                    }
                }
            }
        }
    }

    // Opened by a press, the cell menu may not have the keyboard.
    Shortcut { sequence: "Esc"; enabled: cellMenu.visible; onActivated: cellMenu.close() }

    // A press outside every Set popup and help pane closes them all. Over the
    // popups so as to see each press, which it only watches and lets through.
    // A press on a column header is the header's: a left one closes the popup
    // or carries it over to that column, a right one leaves it open.
    Item {
        id: outsidePress
        parent: Overlay.overlay
        anchors.fill: parent
        z: 100000
        // There only while one of them is open: over a menu, it would keep
        // a click outside from closing it.
        visible: !cellMenu.visible && helps.concat(panels).some(function(p) { return p.visible; })
        readonly property var helps: [filterHelp, formatHelp, prefixHelp, scaleHelp]
        readonly property var panels: [columnPopup, typePopup, unitPopup, formatPopup]
        function within(item, at) {
            return !!item && item.contains(item.mapFromItem(null, at.x, at.y));
        }
        function pressed(at) {
            var all = helps.concat(panels);
            for (var i = 0; i < all.length; i++)
                if (all[i].visible && within(all[i].contentItem.parent, at))
                    return;
            if (unitsDialog.visible)
                return;
            for (var h = 0; h < helps.length; h++)
                if (helps[h].visible)
                    helps[h].close();
            if (!within(headRow, at))
                win.closeMeta();
        }
        PointHandler {
            acceptedButtons: Qt.LeftButton | Qt.RightButton
            onActiveChanged: if (active) outsidePress.pressed(point.scenePosition)
        }
    }

    // The formats, from `Set format…`: `resources/format_help.txt` in the engine.
    LegendPopup {
        id: formatHelp
        // The group of the column type, as in the format help: `Real`, `Quantity`...
        title: "Formats [" + file.formatGroup(formatPopup.type) + "]"
        // 15% narrower than the other legends.
        width: Math.min(Math.round(win.fontSize * 28.5), win.width - 16)
        // A press in the scales beside it does not close it.
        closePolicy: scaleHelp.visible ? Popup.NoAutoClose : Popup.CloseOnEscape | Popup.CloseOnPressOutside
        // The `;` row opens the scales beside it.
        link: function() { scaleHelp.openBeside(formatHelp); }
        source: function() { return file.formatHelp(formatPopup.type); }
        back: function() { formatPopup.visible ? field.forceActiveFocus() : grid.forceActiveFocus(); }
    }

    // The operators, from `Apply filter…`: `resources/filter_help.txt`.
    LegendPopup {
        id: filterHelp
        readonly property string kind: columnPopup.col >= 0 && win.sheet.columns[columnPopup.col]
            ? win.sheet.columns[columnPopup.col].type : ""
        title: "Operators" + (kind.length > 0 ? " for " + kind : "")
        source: function() { return file.filterHelp(kind); }
        back: function() { columnPopup.visible ? filterField.forceActiveFocus() : grid.forceActiveFocus(); }
    }

    // The prefixes, from `Set unit…`: what each is called and how big it is.
    // The SI ones are powers of ten, and the binary ones, for bits and bytes
    // alone, powers of two.
    Popup {
        id: prefixHelp
        z: 10
        padding: 8
        width: Math.min(Math.round(win.fontSize * 24), win.width - 16)
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        property var table: []
        // How much taller than its usual height the list has been dragged.
        property real stretch: 0
        // The widths of the columns, in ems of the text, for the head and the rows alike.
        readonly property var widths: [3.6, 5, 3.2, 7]
        function colW(i) { return Math.round(win.fontSize * widths[i]); }
        function colX(i) {
            var x = 0;
            for (var k = 0; k < i; k++)
                x += colW(k) + 8;
            return x;
        }
        focus: true
        onOpened: {
            var rows = file.prefixTable().split("\n");
            var out = [];
            for (var i = 0; i < rows.length; i++) {
                var f = rows[i].split("\t");
                if (f.length < 4)
                    continue;
                out.push({symbol: f[0], name: f[1], base: parseInt(f[2]), exp: parseInt(f[3])});
            }
            table = out;
            prefixList.positionViewAtBeginning();
        }
        onClosed: unitPopup.visible ? unitPopup.focusSearch() : grid.forceActiveFocus()
        // Beside the box it came from, to its right where there is room.
        function openBeside(box) {
            parent = box.parent;
            var right = box.x + box.width + 6;
            var here = box.parent.mapToItem(null, right, 0).x;
            x = here + width <= win.width - 8 ? right : Math.max(-box.parent.mapToItem(null, 0, 0).x + 8, box.x - width - 6);
            y = box.y;
            open();
        }
        // `10^3`, `2^10`.
        function power(p) {
            return p.base + "^" + p.exp;
        }
        // 2^n in full, by doubling a digit string (QML has no BigInt).
        function exactPower(n) {
            var d = [1];
            for (var i = 0; i < n; i++) {
                var carry = 0;
                for (var j = 0; j < d.length; j++) {
                    var v = d[j] * 2 + carry;
                    d[j] = v % 10;
                    carry = v >= 10 ? 1 : 0;
                }
                if (carry)
                    d.push(1);
            }
            return d.reverse().join("");
        }
        // The size in figures up to mega, mebi and down to micro: `1000`,
        // `0.001`, `1048576`; past those in e notation, `1e12`, `1.074e9`.
        function value(p) {
            if (p.base === 2)
                return p.exp <= 20 ? exactPower(p.exp) : Math.pow(2, p.exp).toExponential(3).replace("e+", "e");
            if (p.exp >= 0 && p.exp <= 6)
                return "1" + "0".repeat(p.exp);
            if (p.exp < 0 && p.exp >= -6)
                return "0." + "0".repeat(-p.exp - 1) + "1";
            return "1e" + p.exp;
        }
        background: Rectangle {
            color: win.overColor
            border.color: win.lineColor
            radius: 3
        }
        contentItem: ColumnLayout {
            spacing: 4
            // Escape and Enter close it, and not the box it came from.
            focus: true
            Keys.onEscapePressed: prefixHelp.close()
            Keys.onReturnPressed: prefixHelp.close()
            Keys.onEnterPressed: prefixHelp.close()
            SelectText {
                Layout.fillWidth: true
                text: "Prefixes"
                color: win.textColor
                font.family: win.font.family
                font.pixelSize: win.fontSize
                font.bold: true
                MoveHandle { anchors.fill: parent; box: prefixHelp }
            }
            SelectText {
                Layout.fillWidth: true
                Layout.maximumWidth: prefixHelp.availableWidth
                wrapMode: TextEdit.Wrap
                text: "Put before a unit: 1km is 1000m. Use binary ones for data: 1Kib is 1024b. Use with a dot for numbers: 1M. is 1,000,000."
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            // The head and the rows are laid out by the same fixed columns, so
            // that they line up whatever the text in them.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.8)
                Repeater {
                    model: ["Symbol", "Name", "Power", "Size"]
                    SelectText {
                        required property int index
                        required property string modelData
                        x: prefixHelp.colX(index)
                        width: prefixHelp.colW(index)
                        anchors.verticalCenter: parent.verticalCenter
                        horizontalAlignment: TextEdit.AlignLeft
                        clip: true
                        text: modelData
                        color: win.mutedColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                        font.bold: true
                    }
                }
            }
            ListView {
                id: prefixList
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(Math.round(win.fontSize * 4), Math.min(
                    Math.min(contentHeight, Math.round(win.fontSize * 22)) + prefixHelp.stretch,
                    Math.round(win.height * 0.7), win.roomFor(prefixList, prefixHelp.y, Math.round(win.fontSize * 7))))
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: prefixHelp.table
                ScrollBar.vertical: ScrollBar {}
                delegate: Item {
                    id: prefixRow
                    required property var modelData
                    width: ListView.view.width
                    height: Math.round(win.fontSize * 1.6)
                    Repeater {
                        model: [
                            [prefixRow.modelData.symbol, true],
                            [prefixRow.modelData.name, false],
                            [prefixHelp.power(prefixRow.modelData), false],
                            [prefixHelp.value(prefixRow.modelData), false]
                        ]
                        SelectText {
                            required property int index
                            required property var modelData
                            x: prefixHelp.colX(index)
                            width: prefixHelp.colW(index)
                            anchors.verticalCenter: parent.verticalCenter
                            horizontalAlignment: TextEdit.AlignLeft
                            clip: true
                            text: modelData[0]
                            color: win.textColor
                            font.family: modelData[1] ? win.monoFamily : win.font.family
                            font.pixelSize: win.smallSize
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                PopupButton {
                    text: "Close"
                    primary: true
                    onClicked: prefixHelp.close()
                }
            }
            // A handle on the bottom edge to stretch the list down by.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.smallSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: prefixStretch.containsMouse || prefixStretch.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: prefixStretch
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.SizeVerCursor
                    property real fromY: 0
                    property real was: 0
                    onPressed: function(mouse) {
                        fromY = mapToItem(null, mouse.x, mouse.y).y;
                        was = prefixHelp.stretch;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        var most = win.roomFor(prefixList, prefixHelp.y, Math.round(win.fontSize * 7))
                            - Math.min(prefixList.contentHeight, Math.round(win.fontSize * 22));
                        prefixHelp.stretch = Math.min(Math.max(0, most), Math.max(-Math.round(win.fontSize * 6),
                            was + mapToItem(null, mouse.x, mouse.y).y - fromY));
                    }
                }
            }
        }
    }

    // The scales, from the `;` row of the Formats pane: the words that follow
    // a `;` in a format, and the power of ten each stands for.
    Popup {
        id: scaleHelp
        z: 10
        padding: 8
        width: Math.min(Math.round(win.fontSize * 28), win.width - 16)
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        property var table: []
        // How much taller than its usual height the list has been dragged.
        property real stretch: 0
        // The widths of the columns, in ems of the text, for the head and the rows alike.
        readonly property var widths: [8.4, 11, 4]
        function colW(i) { return Math.round(win.fontSize * widths[i]); }
        function colX(i) {
            var x = 0;
            for (var k = 0; k < i; k++)
                x += colW(k) + 8;
            return x;
        }
        focus: true
        onOpened: {
            var rows = file.scaleTable().split("\n");
            var out = [];
            for (var i = 0; i < rows.length; i++) {
                var f = rows[i].split("\t");
                if (f.length < 3)
                    continue;
                out.push({symbol: f[0], name: f[1], exp: parseInt(f[2])});
            }
            table = out;
            scaleList.positionViewAtBeginning();
        }
        onClosed: formatHelp.visible ? formatHelp.forceActiveFocus() : grid.forceActiveFocus()
        // Beside the box it came from, to its right where there is room.
        function openBeside(box) {
            parent = box.parent;
            var right = box.x + box.width + 6;
            var here = box.parent.mapToItem(null, right, 0).x;
            x = here + width <= win.width - 8 ? right : Math.max(-box.parent.mapToItem(null, 0, 0).x + 8, box.x - width - 6);
            y = box.y;
            open();
        }
        // `10^3`, `10^-6`.
        function power(p) {
            return "10^" + p.exp;
        }
        background: Rectangle {
            color: win.overColor
            border.color: win.lineColor
            radius: 3
        }
        contentItem: ColumnLayout {
            spacing: 4
            // Escape and Enter close it, and not the box it came from.
            focus: true
            Keys.onEscapePressed: scaleHelp.close()
            Keys.onReturnPressed: scaleHelp.close()
            Keys.onEnterPressed: scaleHelp.close()
            SelectText {
                Layout.fillWidth: true
                text: "Scales"
                color: win.textColor
                font.family: win.font.family
                font.pixelSize: win.fontSize
                font.bold: true
                MoveHandle { anchors.fill: parent; box: scaleHelp }
            }
            SelectText {
                Layout.fillWidth: true
                Layout.maximumWidth: scaleHelp.availableWidth
                wrapMode: TextEdit.Wrap
                text: "Put after a ; in a format: the number is shown as so many of it, and the word follows. A scale is a power of ten and no unit: 5ppm is 0.000005."
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            // The head and the rows are laid out by the same fixed columns, so
            // that they line up whatever the text in them.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.8)
                Repeater {
                    model: ["Word", "Name", "Power"]
                    SelectText {
                        required property int index
                        required property string modelData
                        x: scaleHelp.colX(index)
                        width: scaleHelp.colW(index)
                        anchors.verticalCenter: parent.verticalCenter
                        horizontalAlignment: TextEdit.AlignLeft
                        clip: true
                        text: modelData
                        color: win.mutedColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                        font.bold: true
                    }
                }
            }
            ListView {
                id: scaleList
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(Math.round(win.fontSize * 4), Math.min(
                    Math.min(contentHeight, Math.round(win.fontSize * 22)) + scaleHelp.stretch,
                    Math.round(win.height * 0.7), win.roomFor(scaleList, scaleHelp.y, Math.round(win.fontSize * 7))))
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: scaleHelp.table
                ScrollBar.vertical: ScrollBar {}
                delegate: Item {
                    id: scaleRow
                    required property var modelData
                    // A rule between the runs of words.
                    readonly property bool rule: modelData.symbol === "-"
                    width: ListView.view.width
                    height: rule ? 9 : Math.round(win.fontSize * 1.6)
                    Rectangle {
                        visible: scaleRow.rule
                        anchors.verticalCenter: parent.verticalCenter
                        // Short of the scroll bar.
                        width: parent.width - 14
                        height: 1
                        color: win.lineColor
                    }
                    Repeater {
                        model: scaleRow.rule ? [] : [
                            [scaleRow.modelData.symbol, true],
                            [scaleRow.modelData.name, false],
                            [scaleHelp.power(scaleRow.modelData), false]
                        ]
                        SelectText {
                            required property int index
                            required property var modelData
                            x: scaleHelp.colX(index)
                            width: scaleHelp.colW(index)
                            anchors.verticalCenter: parent.verticalCenter
                            horizontalAlignment: TextEdit.AlignLeft
                            clip: true
                            text: modelData[0]
                            color: win.textColor
                            font.family: modelData[1] ? win.monoFamily : win.font.family
                            font.pixelSize: win.smallSize
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                PopupButton {
                    text: "Close"
                    primary: true
                    onClicked: scaleHelp.close()
                }
            }
            // A handle on the bottom edge to stretch the list down by.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.smallSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: scaleStretch.containsMouse || scaleStretch.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: scaleStretch
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.SizeVerCursor
                    property real fromY: 0
                    property real was: 0
                    onPressed: function(mouse) {
                        fromY = mapToItem(null, mouse.x, mouse.y).y;
                        was = scaleHelp.stretch;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        var most = win.roomFor(scaleList, scaleHelp.y, Math.round(win.fontSize * 7))
                            - Math.min(scaleList.contentHeight, Math.round(win.fontSize * 22));
                        scaleHelp.stretch = Math.min(Math.max(0, most), Math.max(-Math.round(win.fontSize * 6),
                            was + mapToItem(null, mouse.x, mouse.y).y - fromY));
                    }
                }
            }
        }
    }


    // The format a column shows its values in, from `Set format…`, as the
    // filter box takes an expression: a field seeded with the format in use,
    // or an example of one where there is none, checked as it is typed, with
    // what is wrong with it said under it. Apply applies it and stays open, to
    // try another; Enter does the same, and Enter again, with nothing left to
    // apply, closes. Under the field are formats the column's type takes, each
    // with what it shows: one taken goes into the field. An empty field is no
    // format. Close, Esc, or a click elsewhere, leaves what was last applied.
    Popup {
        id: formatPopup
        property int col: 0
        property string type: ""
        property string unit: ""
        // The format in force, and what is wrong with the field, or "".
        property string applied: ""
        property string fault: ""
        property var choices: []
        // Whether a column picked declares no type, which the labels then say.
        property bool untyped: false
        // How much taller than usual the list has been stretched.
        property real stretch: 0
        // Room added under the list, which makes the box about a fifth taller.
        readonly property int extra: Math.round(win.fontSize * 4.5)
        readonly property bool changed: fault.length === 0 && field.text.trim() !== applied
        padding: 8
        width: win.setPopupWidth
        // Escape and Enter, and a click in the legend beside it, are the
        // legend's, with it open.
        closePolicy: formatHelp.visible || scaleHelp.visible ? Popup.NoAutoClose : Popup.CloseOnEscape
        onClosed: win.metaClosed()
        onOpened: Qt.callLater(focusField)
        function focusField() { field.forceActiveFocus(); field.selectAll(); }

        // The width of the widest format listed, for the column they stand in.
        FontMetrics {
            id: formatMetrics
            font.family: win.monoFamily
            font.pixelSize: win.smallSize
        }
        readonly property real formatWidth: {
            var most = 0;
            for (var i = 0; i < choices.length; i++)
                most = Math.max(most, formatMetrics.advanceWidth(choices[i].format));
            return Math.ceil(most) + 4;
        }
        function now() {
            var column = win.sheet.columns[win.selLeft];
            return column && column.format ? column.format : "";
        }
        function show(c, item) {
            col = c;
            parent = item;
            var column = win.sheet.columns[c];
            type = win.sheet.isConsts ? "Quantity" : column ? column.type : "";
            unit = column && column.unit ? column.unit : "";
            var lines = file.formatChoices(type, unit).split("\n"), list = [];
            for (var i = 0; i < lines.length; i++) {
                var f = lines[i].split("\t");
                if (f.length >= 2 && f[0] !== "")
                    list.push({format: f[0], shows: f[1]});
            }
            // A column that declares no type takes only `general`.
            var undeclared = false;
            var picked = win.selCols();
            for (var s = 0; !win.sheet.isConsts && s < picked.length; s++)
                undeclared = undeclared || !!(win.sheet.columns[picked[s]] && !win.sheet.columns[picked[s]].declared);
            var general = undeclared && win.checkFormatOf("general").length === 0;
            untyped = undeclared;
            if (undeclared)
                list = general ? [{format: "general", shows: "natural, but inexact"}] : [];
            choices = list;
            applied = now();
            // What is in force, or the first of those the type takes, never
            // a bare `general`: a column with a unit is seeded `mm; general`.
            var seed = list.find(function(f) { return f.format !== "general"; });
            field.text = applied.length > 0 ? applied
                : undeclared ? ""
                : seed ? seed.format : "";
            marked = -1;
            check();
            win.placeBeside(formatPopup, item);
            open();
            field.forceActiveFocus();
            field.selectAll();
        }
        function check() {
            fault = win.checkFormatOf(file.unitWords(type, field.text));
        }
        // Apply what is in the field and stay open.
        function apply() {
            check();
            if (fault.length > 0 || !changed)
                return;
            // A unit named in words turns into its symbol, with the cursor
            // after it for a `; .0f` to follow.
            var words = file.unitWords(type, field.text);
            if (words !== field.text) {
                field.text = words;
                field.cursorPosition = words.length;
                field.forceActiveFocus();
            }
            var problem = win.setFormatOf(field.text);
            if (problem.length > 0) {
                fault = problem;
                return;
            }
            applied = field.text.trim();
        }
        function submit() {
            check();
            if (fault.length > 0)
                return;
            if (changed)
                apply();
            else
                close();
        }
        // The choice marked, which is in the field.
        property int marked: -1
        function take(i) {
            if (i < 0 || i >= choices.length)
                return;
            field.text = choices[i].format;
            marked = i;
            field.cursorPosition = field.text.length;
            choiceList.positionViewAtIndex(i, ListView.Contain);
            field.forceActiveFocus();
        }
        Connections {
            target: win
            // Not read at once, as for the pickers: an undo or a redo brings
            // back the format that was in force.
            function onSnapChanged() {
                if (!formatPopup.visible)
                    return;
                Qt.callLater(function() {
                    if (!formatPopup.visible)
                        return;
                    var n = formatPopup.now();
                    if (n !== formatPopup.applied) {
                        formatPopup.applied = n;
                        field.text = n;
                    }
                });
            }
        }

        background: Rectangle {
            color: win.overColor
            border.color: win.lineColor
            radius: 3
        }
        contentItem: ColumnLayout {
            // Tab goes round these, the text box and then the buttons.
            function ring() { return [field, formatClear, formatLegend, formatScales, formatApply, formatClose]; }
            // F4 goes on to the next Set panel. The window's shortcut does not reach
            // here while a box has the keyboard, so the key is taken as it comes up
            // from the control that has it.
            Keys.onPressed: function(event) {
                if (event.key === Qt.Key_F4) {
                    event.accepted = true;
                    win.cycleMeta((event.modifiers & Qt.ShiftModifier) ? -1 : 1);
                }
            }
            spacing: 4
            // A handle to drag the box by, out of the way of the cells.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.captionSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.captionSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: formatGrip.containsMouse || formatGrip.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: formatGrip
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: pressed ? Qt.ClosedHandCursor : Qt.OpenHandCursor
                    property real fromX: 0
                    property real fromY: 0
                    onPressed: function(mouse) {
                        fromX = mouse.x;
                        fromY = mouse.y;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        formatPopup.x += mouse.x - fromX;
                        formatPopup.y += mouse.y - fromY;
                    }
                }
            }
            SelectText {
                Layout.fillWidth: true
                Layout.maximumWidth: formatPopup.availableWidth
                clip: true
                text: "Format of " + (win.sheet.columns[formatPopup.col] ? win.sheet.columns[formatPopup.col].name : "")
                    + (formatPopup.untyped ? ":"
                        : " (" + formatPopup.type + (formatPopup.unit ? ", " + formatPopup.unit : "") + ")")
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.fontSize * 2.1)
                color: "transparent"
                radius: 2
                border.color: formatPopup.fault.length > 0 ? win.errorColor
                    : field.activeFocus ? win.accentColor : win.lineColor
                TextInput {
                    id: field
                    anchors.fill: parent
                    activeFocusOnTab: true
                    Keys.onTabPressed: function(event) { event.accepted = win.cycle(field, 1); }
                    Keys.onBacktabPressed: function(event) { event.accepted = win.cycle(field, -1); }
                    anchors.leftMargin: 6
                    anchors.rightMargin: 6
                    verticalAlignment: TextInput.AlignVCenter
                    clip: true
                    color: win.textColor
                    selectionColor: win.selectionFill
                    selectByMouse: true
                    font.family: win.monoFamily
                    font.pixelSize: win.fontSize
                    onTextChanged: {
                        formatPopup.marked = -1;
                        formatPopup.check();
                    }
                    // Undo and redo are the document's, for a format just
                    // applied, while the field holds what was applied.
                    function historyKey(event) {
                        if (field.text.trim() !== formatPopup.applied)
                            return "";
                        if (event.matches(StandardKey.Undo))
                            return "undo";
                        if (event.matches(StandardKey.Redo)
                                || ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_Y))
                            return "redo";
                        return "";
                    }
                    Keys.onShortcutOverride: function(event) {
                        if (historyKey(event).length > 0)
                            event.accepted = true;
                    }
                    Keys.onPressed: function(event) {
                        var which = historyKey(event);
                        if (which.length === 0)
                            return;
                        event.accepted = true;
                        if (which === "undo")
                            file.undo();
                        else
                            file.redo();
                    }
                    Keys.onReturnPressed: formatPopup.submit()
                    Keys.onEnterPressed: formatPopup.submit()
                    // Up and Down try the formats under it one by one; past the
                    // last, Down goes on to the buttons.
                    Keys.onDownPressed: {
                        if (formatPopup.marked < formatPopup.choices.length - 1)
                            formatPopup.take(formatPopup.marked + 1);
                        else if (formatApply.enabled)
                            formatApply.forceActiveFocus();
                        else
                            formatClose.forceActiveFocus();
                    }
                    Keys.onUpPressed: formatPopup.take(Math.max(0, formatPopup.marked - 1))
                }
            }
            // What is wrong with it, or what reads.
            SelectText {
                visible: formatPopup.fault.length > 0
                Layout.fillWidth: true
                Layout.maximumWidth: formatPopup.availableWidth
                // One line: a fault is a few words, and past the width of the
                // pane it is cut short.
                clip: true
                text: formatPopup.fault
                color: win.errorColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            SelectText {
                visible: formatPopup.choices.length > 0
                Layout.topMargin: 2
                text: "Format examples for " + (formatPopup.untyped ? "[type not set]" : formatPopup.type) + ":"
                color: win.mutedColor
                font.family: win.font.family
                font.pixelSize: win.smallSize
            }
            ListView {
                id: choiceList
                Layout.fillWidth: true
                Layout.preferredHeight: Math.max(Math.round(win.fontSize * 4), Math.min(
                    Math.min(contentHeight, Math.round(win.fontSize * 12)) + formatPopup.extra + formatPopup.stretch,
                    Math.round(win.height * 0.7), win.roomFor(choiceList, formatPopup.y, Math.round(win.fontSize * 7))))
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: formatPopup.choices
                ScrollBar.vertical: ScrollBar {}
                delegate: Rectangle {
                    id: choice
                    required property int index
                    required property var modelData
                    width: ListView.view.width
                    height: Math.round(win.fontSize * 1.9)
                    radius: 3
                    // Nothing drawn past the row, whatever the text is.
                    clip: true
                    color: formatPopup.marked === index
                        ? Qt.rgba(win.accentColor.r, win.accentColor.g, win.accentColor.b, 0.22)
                        : choiceArea.containsMouse ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08)
                        : "transparent"
                    // The format in a column of its own, and what it shows beside
                    // it, cut short rather than past the edge.
                    SelectText {
                        id: formatText
                        x: 8
                        anchors.verticalCenter: parent.verticalCenter
                        // As wide as the longest format, but never past 45% of the row.
                        width: Math.min(formatPopup.formatWidth, Math.round(parent.width * 0.45))
                        clip: true
                        text: choice.modelData.format
                        color: win.textColor
                        font.family: win.monoFamily
                        font.pixelSize: win.smallSize
                    }
                    SelectText {
                        id: showsText
                        anchors.verticalCenter: parent.verticalCenter
                        anchors.left: formatText.right
                        anchors.leftMargin: 8
                        anchors.right: parent.right
                        anchors.rightMargin: 8
                        clip: true
                        text: choice.modelData.shows
                        color: win.mutedColor
                        font.family: win.font.family
                        font.pixelSize: win.smallSize
                    }
                    RowSelect {
                        id: choiceArea
                        anchors.fill: parent
                        texts: [formatText, showsText]
                        onPicked: formatPopup.take(choice.index)
                        onChosen: {
                            formatPopup.take(choice.index);
                            formatPopup.apply();
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.topMargin: 2
                spacing: 6
                PopupButton {
                    id: formatClear
                    text: "Clear format"
                    enabled: formatPopup.applied.length > 0 || field.text.length > 0
                    opacity: enabled ? 1 : 0.4
                    onClicked: {
                        field.text = "";
                        formatPopup.apply();
                        field.forceActiveFocus();
                    }
                }
                PopupButton {
                    id: formatLegend
                    text: "Formats"
                    muted: true
                    onClicked: formatHelp.openBeside(formatPopup)
                }
                // The words for a `;` in a format, for the types that take one.
                PopupButton {
                    id: formatScales
                    text: "Scales"
                    muted: true
                    visible: file.formatGroup(formatPopup.type) === "Real"
                    onClicked: scaleHelp.openBeside(formatHelp.visible ? formatHelp : formatPopup)
                }
                Item { Layout.fillWidth: true }
                // Lit while there is a format that reads and is not in force.
                PopupButton {
                    id: formatApply
                    text: "Apply"
                    primary: formatPopup.changed
                    enabled: formatPopup.changed
                    opacity: enabled ? 1 : 0.4
                    onClicked: {
                        formatPopup.apply();
                        field.forceActiveFocus();
                    }
                    Keys.onRightPressed: formatClose.forceActiveFocus()
                    Keys.onUpPressed: field.forceActiveFocus()
                }
                PopupButton {
                    id: formatClose
                    text: "Close"
                    primary: !formatPopup.changed
                    onClicked: formatPopup.close()
                    Keys.onLeftPressed: if (formatApply.enabled) formatApply.forceActiveFocus()
                    Keys.onUpPressed: field.forceActiveFocus()
                }
            }
            // A handle on the bottom edge to stretch the list down by.
            Item {
                Layout.fillWidth: true
                implicitHeight: Math.round(win.smallSize * 1.1)
                Rectangle {
                    anchors.centerIn: parent
                    width: Math.round(win.smallSize * 3)
                    height: 3
                    radius: 1.5
                    color: win.mutedColor
                    opacity: formatStretch.containsMouse || formatStretch.pressed ? 1 : 0.5
                }
                MouseArea {
                    id: formatStretch
                    anchors.fill: parent
                    hoverEnabled: true
                    cursorShape: Qt.SizeVerCursor
                    property real fromY: 0
                    property real was: 0
                    onPressed: function(mouse) {
                        fromY = mapToItem(null, mouse.x, mouse.y).y;
                        was = formatPopup.stretch;
                    }
                    onPositionChanged: function(mouse) {
                        if (!pressed)
                            return;
                        var most = win.roomFor(choiceList, formatPopup.y, Math.round(win.fontSize * 7))
                            - Math.min(choiceList.contentHeight, Math.round(win.fontSize * 12)) - formatPopup.extra;
                        formatPopup.stretch = Math.min(Math.max(0, most), Math.max(-Math.round(win.fontSize * 6),
                            was + mapToItem(null, mouse.x, mouse.y).y - fromY));
                    }
                }
            }
        }
    }

    // ---- a sheet's menu: see `SheetEntry` ----------------------------------

    // Whether the clipboard holds a sheet, and whether the sheet's columns
    // are all shown by `general`, looked at as a sheet's menu opens.
    property bool sheetOnClipboard: false
    property bool sheetIsGeneral: false
    function lookAtSheet(i) {
        sheetOnClipboard = file.isSheetText(clipboard.takeSheet());
        sheetIsGeneral = i < tabs.length && !tabs[i].isConsts && file.sheetGeneral(i);
    }
    function sheetEntryText(act) {
        switch (act) {
        case "insert": return "Insert sheet";
        case "copy": return "Copy sheet";
        case "paste": return "Paste sheet";
        case "duplicate": return "Duplicate sheet";
        case "rename": return "Rename sheet";
        case "general": return sheetIsGeneral ? "Clear format general" : "Set format general";
        case "copyIn": return "Copy into the document";
        case "delete": return "Delete sheet";
        case "deleteAll": return "Delete All";
        case "window": return "Open in new window";
        }
        return "";
    }
    function sheetEntryShown(act, i) {
        if (i >= tabs.length)
            return false;
        // The constants are a sheet of their own, which is not edited here.
        var isSheet = !tabs[i].isConsts;
        switch (act) {
        case "copyIn": return isSheet && !!tabs[i].from && !tabs[i].view;
        case "deleteAll": return !isSheet;
        case "window": return true;
        default: return isSheet;
        }
    }
    function sheetEntryEnabled(act) {
        return act !== "paste" || sheetOnClipboard;
    }
    // Each shows the sheet first, with the whole of it selected, but the
    // last, which leaves it as it is: the two are then side by side, a
    // window each.
    function sheetEntryRun(act, i) {
        if (act === "window") {
            newWindow(i);
            return;
        }
        goToSheet(i);
        var problem = "";
        switch (act) {
        case "insert":
            newSheet(true);
            break;
        // A sheet to another file, or back into this one, by the clipboard.
        case "copy":
            var text = file.sheetText(i);
            if (text.length > 0) {
                clipboard.putSheet(text);
                warn("Copied sheet " + tabs[i].name, 2500);
            }
            break;
        case "paste":
            var said = file.pasteSheetText(clipboard.takeSheet(), i);
            if (said.indexOf("warning:") === 0) {
                switchTab(i + 1);
                warn("Pasted; this file has no " + said.substring(8) + ", which its formulas use", 9000);
            } else if (said.length > 0) {
                errorDialog.say(said);
            } else {
                switchTab(i + 1);
            }
            break;
        case "duplicate":
            problem = file.duplicateSheet(i);
            if (problem.length === 0)
                switchTab(i + 1);
            break;
        case "rename":
            promptDialog.ask("renameSheet");
            break;
        // Every column that takes it shown by `general`, each in its own
        // unit, `Length[mm; general]`; or taken off them all.
        case "general":
            problem = file.setSheetGeneral(i, !sheetIsGeneral);
            break;
        // A table over a file, written into the document as a sheet of its
        // own, to be edited: refused, with why, where it is too big.
        case "copyIn":
            problem = file.copyIntoDocument(i);
            break;
        case "delete":
            deleteSheet();
            break;
        case "deleteAll":
            deleteAllConstants();
            break;
        }
        if (problem.length > 0)
            errorDialog.say(problem);
    }

    // Right-click on a sheet's tab.
    Menu {
        id: tabMenu
        // The tab this menu was opened on, which is not the tab shown unless
        // it already was.
        property int index: 0
        onAboutToShow: win.lookAtSheet(index)
        // An entry may have opened a dialog, which keeps the keyboard.
        onClosed: {
            if (promptDialog.visible)
                promptDialog.takeFocus();
            else
                grid.forceActiveFocus();
        }
        topPadding: 4
        bottomPadding: 4
        width: Math.round(win.fontSize * 15)

        // The entries of a sheet, as the grid's menu has them too, with the
        // whole sheet selected: see `SheetEntry`.
        SheetEntry { act: "insert"; at: tabMenu.index }
        SheetEntry { act: "copy"; at: tabMenu.index }
        SheetEntry { act: "paste"; at: tabMenu.index }
        SheetEntry { act: "duplicate"; at: tabMenu.index }
        SheetEntry { act: "rename"; at: tabMenu.index }
        SheetEntry { act: "copyIn"; at: tabMenu.index }
        SheetEntry { act: "delete"; at: tabMenu.index }
        SheetEntry { act: "deleteAll"; at: tabMenu.index }
        SheetEntry { act: "general"; at: tabMenu.index }
        MenuRule { visible: win.sheetEntryShown("rule", tabMenu.index) }
        SheetEntry { act: "window"; at: tabMenu.index }
    }

    // ---- dialogs -----------------------------------------------------------

    Dialogs.FileDialog {
        id: openDialog
        title: "Open file"
        fileMode: Dialogs.FileDialog.OpenFile
        // A workbook, a CSV file, JSON or Parquet is imported: it opens as a new file.
        nameFilters: ["Files, workbooks, CSV, JSON and Parquet (*.omx *.xlsx *.csv *.json *.parquet)", "Omasheet (*.omx)", "All files (*)"]
        // Opens in the folder of the last file opened or saved, even after
        // a restart, with that file picked. The folder is set as well as the
        // file: a native dialog goes by the folder.
        function show() {
            var last = file.lastFile();
            if (last.length > 0) {
                currentFolder = Qt.url("file://" + encodeURI(last.substring(0, last.lastIndexOf("/"))));
                selectedFile = Qt.url("file://" + encodeURI(last));
            }
            open();
        }
        // The file opens as a document of its own, in a window of its own.
        onAccepted: win.openFile(selectedFile)
    }

    Dialogs.FileDialog {
        id: frameDialog
        title: "Dataframe file"
        fileMode: Dialogs.FileDialog.OpenFile
        nameFilters: ["Parquet and CSV (*.parquet *.csv)", "All files (*)"]
        onAccepted: promptDialog.dataUrl = selectedFile
        onRejected: if (promptDialog.dataUrl.toString().length === 0) frameBox.checked = false
    }

    // What to save the report as, asked as an export is.
    Dialog {
        font.pixelSize: win.dialogSize
        id: reportChoice
        anchors.centerIn: parent
        modal: true
        focus: true
        width: 460
        title: "Save report"
        onOpened: markdownButton.forceActiveFocus()
        function choose(kind) {
            close();
            reportDialog.ask(kind);
        }
        Shortcut { sequence: "M"; enabled: reportChoice.visible; onActivated: reportChoice.choose("md") }
        Shortcut { sequence: "W"; enabled: reportChoice.visible; onActivated: reportChoice.choose("html") }
        Shortcut { sequence: "P"; enabled: reportChoice.visible; onActivated: reportChoice.choose("pdf") }
        ColumnLayout {
            width: parent.width
            spacing: 10
            Button {
                id: markdownButton
                Layout.fillWidth: true
                text: "Markdown (.md)    M"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: reportChoice.choose("md")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
            Button {
                Layout.fillWidth: true
                text: "Web page (.html)    W"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: reportChoice.choose("html")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
            Button {
                Layout.fillWidth: true
                text: "PDF (.pdf)    P"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: reportChoice.choose("pdf")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
        }
        standardButtons: Dialog.Cancel
    }

    Dialogs.FileDialog {
        id: reportDialog
        property string kind: "pdf"
        title: "Save the report"
        fileMode: Dialogs.FileDialog.SaveFile
        nameFilters: kind === "md" ? ["Markdown (*.md)"]
                   : kind === "html" ? ["Web page (*.html)"] : ["PDF (*.pdf)"]
        defaultSuffix: kind
        function ask(as) {
            kind = as;
            var path = file.filePath;
            if (path.length > 0)
                selectedFile = Qt.url("file://" + encodeURI(path.replace(/\.[^.\/]*$/, "") + "-report." + as));
            open();
        }
        onAccepted: {
            var problem = file.saveReport(selectedFile);
            if (problem.length > 0)
                win.notice = problem;
        }
    }

    Dialogs.FileDialog {
        id: plotDialog
        title: "Save the plot"
        fileMode: Dialogs.FileDialog.SaveFile
        nameFilters: ["SVG (*.svg)"]
        defaultSuffix: "svg"
        // The plot that was asked for, and the size it was drawn at.
        property string plot: ""
        property int wide: 0
        property int high: 0
        function ask() {
            plot = win.plotNames[win.plotIndex];
            wide = win.plotDrawW;
            high = win.plotDrawH;
            var path = file.filePath;
            if (path.length > 0)
                selectedFile = Qt.url("file://" + encodeURI(path.replace(/\.[^.\/]*$/, "") + "-" + plot.replace(/[\/\\:]/g, "-") + ".svg"));
            open();
        }
        onAccepted: {
            var problem = file.savePlot(selectedFile, plot, wide, high);
            if (problem.length > 0)
                win.notice = problem;
        }
    }

    Dialogs.FileDialog {
        id: saveDialog
        title: "Save file"
        fileMode: Dialogs.FileDialog.SaveFile
        nameFilters: ["Omasheet (*.omx)"]
        defaultSuffix: "omx"
        onAccepted: {
            win.applySource();
            win.afterSave(file.saveUrl(selectedFile));
        }
        onRejected: win.pendingAction = ""
    }

    // What to export as. Asked here, as not every file chooser offers a
    // choice of file types.
    Dialog {
        font.pixelSize: win.dialogSize
        id: exportChoice
        anchors.centerIn: parent
        modal: true
        focus: true
        width: 460
        title: "Export"
        readonly property bool oneSheet: !win.sheet.isConsts && win.tabs.length > 0
        onClosed: grid.forceActiveFocus()
        onOpened: workbookButton.forceActiveFocus()
        function choose(kind) {
            close();
            win.applySource();
            exportDialog.kind = kind;
            // Beside the file, under its name.
            var name = win.sheet.isConsts ? "" : win.sheet.name;
            exportDialog.selectedFile = file.exportSuggestion(kind, name, exportDialog.currentFolder);
            exportDialog.open();
        }
        Shortcut { sequence: "X"; enabled: exportChoice.visible; onActivated: exportChoice.choose("xlsx") }
        Shortcut { sequence: "C"; enabled: exportChoice.visible && exportChoice.oneSheet; onActivated: exportChoice.choose("csv") }
        Shortcut { sequence: "J"; enabled: exportChoice.visible; onActivated: exportChoice.choose("json") }
        Shortcut { sequence: "P"; enabled: exportChoice.visible && exportChoice.oneSheet; onActivated: exportChoice.choose("parquet") }
        ColumnLayout {
            width: parent.width
            spacing: 10
            Button {
                id: workbookButton
                Layout.fillWidth: true
                text: "Workbook (.xlsx): every sheet    X"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: exportChoice.choose("xlsx")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
            Button {
                Layout.fillWidth: true
                enabled: exportChoice.oneSheet
                text: "CSV (.csv): " + (exportChoice.oneSheet ? "this sheet" : "show a sheet first") + "    C"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: exportChoice.choose("csv")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
            Button {
                Layout.fillWidth: true
                text: "JSON (.json): every sheet    J"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: exportChoice.choose("json")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
            Button {
                Layout.fillWidth: true
                enabled: exportChoice.oneSheet
                text: "Parquet (.parquet): " + (exportChoice.oneSheet ? "this sheet" : "show a sheet first") + "    P"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onClicked: exportChoice.choose("parquet")
                Keys.onReturnPressed: clicked()
                Keys.onEnterPressed: clicked()
            }
        }
        standardButtons: Dialog.Cancel
    }

    // The calculated file as a workbook or JSON, or the sheet shown as CSV.
    Dialogs.FileDialog {
        id: exportDialog
        property string kind: "xlsx"
        title: kind === "csv" ? "Export " + win.sheet.name + " as CSV"
             : kind === "parquet" ? "Export " + win.sheet.name + " as Parquet"
             : kind === "json" ? "Export as JSON" : "Export as a workbook"
        fileMode: Dialogs.FileDialog.SaveFile
        nameFilters: kind === "csv" ? ["CSV (*.csv)"]
                   : kind === "parquet" ? ["Parquet (*.parquet)"]
                   : kind === "json" ? ["JSON (*.json)"] : ["Workbook (*.xlsx)"]
        defaultSuffix: kind
        onAccepted: write(false)
        // Run the export to see what it would lose; where it would write a
        // null in place of a number, nothing is written until that is
        // answered, and answering it runs the export again.
        function write(force) {
            var name = win.sheet.isConsts ? "" : win.sheet.name;
            if (file.exportUrl(selectedFile, kind, name, force)) {
                if (file.notes.length > 0)
                    notesDialog.open();
            } else if (file.exportWarning.length > 0) {
                exportWarning.open();
            }
        }
    }

    // What an export would lose, put before it writes anything.
    Dialog {
        font.pixelSize: win.dialogSize
        id: exportWarning
        anchors.centerIn: parent
        modal: true
        focus: true
        width: Math.min(win.width - 80, 620)
        title: "Export"
        standardButtons: Dialog.Ok | Dialog.Cancel
        onClosed: grid.forceActiveFocus()
        onAccepted: exportDialog.write(true)
        contentItem: TextEdit {
            text: file.exportWarning
            readOnly: true
            selectByMouse: true
            wrapMode: TextEdit.WordWrap
            selectionColor: win.accentColor
            color: win.textColor
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
    }

    // What an import or export changed, rounded or left behind.
    Dialog {
        font.pixelSize: win.dialogSize
        id: notesDialog
        anchors.centerIn: parent
        modal: true
        width: Math.min(win.width - 80, 760)
        title: file.status
        standardButtons: Dialog.Ok
        onAccepted: file.notes = ""
        onClosed: grid.forceActiveFocus()
        // Selectable, to be copied: Ctrl+C copies what is selected, or all
        // of it.
        contentItem: Flickable {
            implicitHeight: Math.min(contentHeight, 360)
            contentHeight: notesText.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            TextEdit {
                id: notesText
                width: parent.width
                text: file.notes
                readOnly: true
                selectByMouse: true
                selectByKeyboard: true
                focus: true
                color: win.textColor
                selectionColor: win.accentColor
                wrapMode: Text.Wrap
                Keys.onPressed: function(event) {
                    if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_C) {
                        if (selectedText.length === 0)
                            selectAll();
                        copy();
                        event.accepted = true;
                    }
                }
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.noteSize
            }
        }
    }

    // Why something could not be done, where it must not be missed.
    Dialog {
        font.pixelSize: win.dialogSize
        id: errorDialog
        anchors.centerIn: parent
        modal: true
        // Over the sheet, which is left as it is rather than dimmed.
        dim: false
        width: 440
        focus: true
        standardButtons: Dialog.Ok
        property string message: ""
        function say(text) {
            message = text;
            open();
        }
        onClosed: grid.forceActiveFocus()
        Shortcut { sequence: "Return"; enabled: errorDialog.visible; onActivated: errorDialog.close() }
        // Selectable, to be copied: Ctrl+C copies what is selected, or all
        // of it.
        contentItem: TextEdit {
            id: errorText
            text: errorDialog.message
            readOnly: true
            selectByMouse: true
            selectByKeyboard: true
            focus: true
            color: win.textColor
            selectionColor: win.accentColor
            wrapMode: Text.Wrap
            Keys.onPressed: function(event) {
                if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_C) {
                    if (selectedText.length === 0)
                        selectAll();
                    copy();
                    event.accepted = true;
                }
            }
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: unitsDialog
        // On whole pixels, so that the border is drawn crisp.
        x: Math.round((parent.width - width) / 2)
        y: Math.round((parent.height - height) / 2)
        modal: true
        // Over the Set popups, and without darkening the window.
        z: 20
        dim: false
        width: 440
        focus: true
        title: "Units"
        standardButtons: Dialog.Yes | Dialog.Cancel
        // Escape cancels; a click outside does not.
        closePolicy: Popup.CloseOnEscape
        property string question: ""
        function ask(text) {
            question = text;
            open();
        }
        // Each button names its key.
        Component.onCompleted: {
            standardButton(Dialog.Yes).text = "Yes    Y";
            standardButton(Dialog.Cancel).text = "Cancel    C";
            // The title and the bar of buttons paint their own backgrounds,
            // in a colour of their own, over the border: the box is the one
            // background.
            if (header && header.background)
                header.background.visible = false;
            if (footer && footer.background)
                footer.background.visible = false;
        }
        // In dark mode a soft light glow lifts it off the Set popup behind it:
        // a few wide, faint layers under the box.
        background: Item {
            // The Material title bar rounds itself to the background's.
            property real radius: 4
            Repeater {
                model: file.darkMode ? 8 : 0
                Rectangle {
                    required property int index
                    anchors.fill: parent
                    anchors.margins: -(index + 1) * 3
                    radius: 4 + (index + 1) * 3
                    antialiasing: true
                    color: Qt.rgba(1, 1, 1, 0.018)
                }
            }
            Rectangle {
                anchors.fill: parent
                color: win.overColor
                border.color: win.lineColor
                radius: 4
            }
        }
        Shortcut { sequence: "Y"; enabled: unitsDialog.visible; onActivated: unitsDialog.accept() }
        Shortcut { sequence: "Return"; enabled: unitsDialog.visible; onActivated: unitsDialog.accept() }
        Shortcut { sequence: "C"; enabled: unitsDialog.visible; onActivated: unitsDialog.reject() }
        SelectText {
            width: parent.width
            text: unitsDialog.question
            wrapMode: TextEdit.Wrap
            color: win.textColor
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        onAccepted: file.rewriteUnits(win.tab)
        // Cancel takes back the change that raised the question, as one step.
        onRejected: file.undo()
        // Back to a Set box still open, or else the sheet.
        onClosed: win.metaClosed()
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: clearStylesDialog
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        title: "Clear"
        standardButtons: Dialog.Ok | Dialog.Cancel
        Shortcut { sequence: "Return"; enabled: clearStylesDialog.visible; onActivated: clearStylesDialog.accept() }
        Label {
            width: parent.width
            text: "Clear all styles from selection?"
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        onAccepted: win.setStyle("clear", 0)
        onClosed: grid.forceActiveFocus()
    }

    // A sheet's colors as a new Omarchy theme, put in use.
    Dialog {
        font.pixelSize: win.dialogSize
        id: themeDialog
        anchors.centerIn: parent
        modal: true
        width: 480
        focus: true
        title: "Apply as theme"
        standardButtons: Dialog.Ok | Dialog.Cancel
        onOpened: { themeName.forceActiveFocus(); themeName.selectAll(); }
        Column {
            width: parent.width
            spacing: 10
            Label {
                width: parent.width
                text: "A new Omarchy theme from the Role and Tint columns of " + win.sheet.name
                    + ". The theme in use gives any color the sheet leaves out."
                wrapMode: Text.Wrap
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
            }
            TextField {
                id: themeName
                width: parent.width
                placeholderText: "Theme name"
                font.family: win.font.family
                font.pixelSize: win.dialogSize
                onAccepted: themeDialog.accept()
            }
        }
        onAccepted: {
            file.status = "Applying the theme " + themeName.text.trim() + "\u2026";
            file.applyOmarchyTheme(win.tab, themeName.text);
        }
        onClosed: grid.forceActiveFocus()
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: deleteSheetDialog
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        title: "Delete sheet"
        standardButtons: Dialog.Ok | Dialog.Cancel
        // Each button names its key.
        Component.onCompleted: {
            standardButton(Dialog.Ok).text = "Delete    D";
            standardButton(Dialog.Cancel).text = "Cancel    C";
        }
        Shortcut { sequence: "D"; enabled: deleteSheetDialog.visible; onActivated: deleteSheetDialog.accept() }
        Shortcut { sequence: "C"; enabled: deleteSheetDialog.visible; onActivated: deleteSheetDialog.reject() }
        Label {
            width: parent.width
            text: "Delete " + win.sheet.name + " and all its cells?"
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        onAccepted: win.deleteSheetNow()
        onClosed: grid.forceActiveFocus()
    }

    Dialog {
        id: deletePlotDialog
        property string plot: ""
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        title: "Delete plot"
        standardButtons: Dialog.Ok | Dialog.Cancel
        // Each button names its key.
        Component.onCompleted: {
            standardButton(Dialog.Ok).text = "Delete    D";
            standardButton(Dialog.Cancel).text = "Cancel    C";
        }
        Shortcut { sequence: "D"; enabled: deletePlotDialog.visible; onActivated: deletePlotDialog.accept() }
        Shortcut { sequence: "C"; enabled: deletePlotDialog.visible; onActivated: deletePlotDialog.reject() }
        Label {
            width: parent.width
            text: "Delete the plot " + deletePlotDialog.plot + "?"
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        onAccepted: {
            win.plotProblem = file.deletePlot(plot);
            win.plotIndex = Math.max(0, win.plotIndex - 1);
        }
        onClosed: grid.forceActiveFocus()
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: deleteConstDialog
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        title: "Delete constant"
        standardButtons: Dialog.Ok | Dialog.Cancel
        // Each button names its key.
        Component.onCompleted: {
            standardButton(Dialog.Ok).text = "Delete    D";
            standardButton(Dialog.Cancel).text = "Cancel    C";
        }
        Shortcut { sequence: "D"; enabled: deleteConstDialog.visible; onActivated: deleteConstDialog.accept() }
        Shortcut { sequence: "C"; enabled: deleteConstDialog.visible; onActivated: deleteConstDialog.reject() }
        Label {
            width: parent.width
            text: "Delete the constant " + (win.constGone >= 0 && win.constGone < win.sheet.nrows ? win.sheet.rows[win.constGone][0].d : "") + "? A formula that reads it will show an error."
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        onAccepted: win.deleteConstantNow()
        onClosed: grid.forceActiveFocus()
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: deleteAllConstsDialog
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        title: "Delete all constants"
        standardButtons: Dialog.Ok | Dialog.Cancel
        // Each button names its key.
        Component.onCompleted: {
            standardButton(Dialog.Ok).text = "Delete    D";
            standardButton(Dialog.Cancel).text = "Cancel    C";
        }
        Shortcut { sequence: "D"; enabled: deleteAllConstsDialog.visible; onActivated: deleteAllConstsDialog.accept() }
        Shortcut { sequence: "C"; enabled: deleteAllConstsDialog.visible; onActivated: deleteAllConstsDialog.reject() }
        Label {
            width: parent.width
            text: "Delete all " + win.sheet.nrows + " constants? Formulas that read them will show errors."
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        onAccepted: win.deleteAllConstantsNow()
        onClosed: grid.forceActiveFocus()
    }

    // The file is read again where another program has changed it. Asked
    // whether or not there are edits here, as vi does, and only while this
    // window is the one in use.
    Timer {
        interval: 1000
        repeat: true
        running: win.active && file.filePath.length > 0
            && !changedDialog.visible && !unsavedDialog.visible && !saveDialog.visible
        onTriggered: if (file.diskChanged()) changedDialog.ask()
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: changedDialog
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        // What a save found, where it was a save that asked; empty where the
        // timer did.
        property string found: ""
        readonly property bool saving: found.length > 0
        readonly property bool missing: found === "missing"
        readonly property bool unreadable: found === "unreadable"
        readonly property bool canReload: !missing && !unreadable
        title: missing ? "File not found" : unreadable ? "File cannot be read" : "File changed on disk"
        function ask() { found = ""; open(); }
        function askSaving() { found = file.outside; open(); }
        // The file is to be looked at, so a window that was closing stays.
        function reload() { close(); win.pendingAction = ""; file.reloadFromDisk(); }
        function keep() {
            close();
            if (saving)
                win.afterSave(file.overwrite());
            else
                file.keepCurrent();
        }
        // Nothing is kept over yet: with the picker cancelled, Save asks again.
        function saveAs() { close(); saveDialog.open(); }
        Shortcut { sequence: "R"; enabled: changedDialog.visible && changedDialog.canReload; onActivated: changedDialog.reload() }
        Shortcut { sequence: "K"; enabled: changedDialog.visible; onActivated: changedDialog.keep() }
        Shortcut { sequence: "S"; enabled: changedDialog.visible && saveAsButton.visible; onActivated: changedDialog.saveAs() }
        Label {
            width: parent.width
            text: file.fileName
                + (changedDialog.missing ? " was moved or deleted."
                    : changedDialog.unreadable ? " cannot be read to see if it has changed."
                    : " was changed by another program.")
                + (changedDialog.saving ? " Nothing has been saved." : "")
                + (changedDialog.canReload && file.modified ? " Reloading drops the changes that are not saved here." : "")
                + (changedDialog.saving && !changedDialog.missing ? " Keeping yours writes over the file." : "")
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        footer: DialogButtonBox {
            Button { visible: changedDialog.canReload; text: "Reload    R"; onClicked: changedDialog.reload() }
            Button { text: (changedDialog.saving || file.modified ? "Keep mine" : "Keep current") + "    K"; onClicked: changedDialog.keep() }
            Button { id: saveAsButton; visible: changedDialog.saving || file.modified; text: "Save as…    S"; onClicked: changedDialog.saveAs() }
        }
        // Escape keeps what is here, and writes nothing: nothing is lost.
        onRejected: { win.pendingAction = ""; file.keepCurrent(); }
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: unsavedDialog
        anchors.centerIn: parent
        modal: true
        width: 440
        focus: true
        title: "Unsaved changes"
        standardButtons: Dialog.Save | Dialog.Discard | Dialog.Cancel
        // Each button names its key.
        Component.onCompleted: {
            standardButton(Dialog.Save).text = "Save    S";
            standardButton(Dialog.Discard).text = "Discard    D";
            standardButton(Dialog.Cancel).text = "Cancel    C";
        }
        Shortcut { sequence: "S"; enabled: unsavedDialog.visible; onActivated: unsavedDialog.accept() }
        Shortcut { sequence: "D"; enabled: unsavedDialog.visible; onActivated: unsavedDialog.discarded() }
        Shortcut { sequence: "C"; enabled: unsavedDialog.visible; onActivated: unsavedDialog.reject() }
        Label {
            width: parent.width
            text: file.fileName + " has changes that are not saved."
            wrapMode: Text.Wrap
            font.family: win.font.family
            font.features: win.font.features
            font.pixelSize: win.dialogSize
        }
        // Saving a new file asks for a name first; the pending action then
        // runs when that dialog is accepted.
        onAccepted: {
            if (win.save()) {
                var action = win.pendingAction;
                win.pendingAction = "";
                win.run(action);
            }
        }
        onDiscarded: {
            var action = win.pendingAction;
            win.pendingAction = "";
            close();
            win.run(action);
        }
        onRejected: win.pendingAction = ""
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: promptDialog
        anchors.centerIn: parent
        modal: true
        width: 460
        property string kind: ""
        property int column: 0
        // Where a new column or sheet goes; -1 for the end.
        property int at: -1
        // The file a new sheet reads its rows from, when it is a dataframe.
        property url dataUrl
        // Asked for a number, in the one box.
        readonly property bool counted: kind === "rows" || kind === "columns"
        // A file's sheet holds no data of its own: a column added to it is a formula.
        readonly property bool formulaOnly: (kind === "column" || kind === "computed")
            && !win.sheet.isConsts && !win.sheet.view && (win.sheet.why || "").length > 0
        readonly property bool needsExpr: kind === "computed" || kind === "const" || kind === "setFormula" || kind === "function"
            || kind === "plot" || kind === "plotData"
            || (kind === "sheet" && formulaBox.checked)
        title: kind === "sheet" ? "New sheet"
             : kind === "plot" ? "New plot"
             : kind === "plotData" ? "Data of plot " + (win.plotNames[win.plotIndex] || "")
             : kind === "plotTitle" ? "Title of plot " + (win.plotNames[win.plotIndex] || "")
             : kind === "renamePlot" ? "Rename plot " + (win.plotNames[win.plotIndex] || "")
             : kind === "rows" ? "Insert rows in " + win.sheet.name
             : kind === "columns" ? "Insert columns in " + win.sheet.name
             : kind === "renameSheet" ? "Rename sheet " + win.sheet.name
             : kind === "rename" ? "Rename column " + (win.sheet.columns[column] ? win.sheet.columns[column].name : "")
             : kind === "column" ? "New column in " + win.sheet.name
             : kind === "computed" ? "New formula column in " + win.sheet.name
             : kind === "setFormula" ? "Set column " + (win.sheet.columns[column] ? win.sheet.columns[column].name : "") + " as formula"
             : kind === "function" ? "New function"
             : "New constant"
        focus: true
        // Not `standardButtons`: Ok would close the dialog before a refused
        // entry could be reported, so the buttons go through `tryAccept`.
        footer: DialogButtonBox {
            standardButtons: DialogButtonBox.Ok | DialogButtonBox.Cancel
            onAccepted: promptDialog.tryAccept()
            onRejected: promptDialog.reject()
        }

        // The name a new sheet is offered: `Sheet1`, or the first after it
        // that no sheet or constant has.
        // The name a new plot is offered: `Plot1`, or the first after it that
        // no plot, sheet or constant has.
        function freePlotName() {
            var taken = {};
            for (var t = 0; t < win.snap.sheets.length; t++)
                taken[win.snap.sheets[t].name] = true;
            for (var c = 0; c < win.snap.consts.length; c++)
                taken[win.snap.consts[c].name] = true;
            for (var p = 0; p < win.plotNames.length; p++)
                taken[win.plotNames[p]] = true;
            var n = 1;
            while (taken["Plot" + n])
                n++;
            return "Plot" + n;
        }

        // The sheet a new plot is first offered: the one on view.
        function plotSheet() {
            if (win.tabs.length > 0 && !win.sheet.isConsts)
                return win.sheet.name;
            return win.snap.sheets.length > 0 ? win.snap.sheets[0].name : "";
        }

        function freeSheetName() {
            var taken = {};
            for (var t = 0; t < win.snap.sheets.length; t++)
                taken[win.snap.sheets[t].name] = true;
            for (var c = 0; c < win.snap.consts.length; c++)
                taken[win.snap.consts[c].name] = true;
            var n = 1;
            while (taken["Sheet" + n])
                n++;
            return "Sheet" + n;
        }

        // Ask for a new thing of kind `what`; a column goes in as column
        // `where`, or at the end.
        function ask(what, where) {
            kind = what;
            at = where === undefined ? -1 : where;
            column = win.curCol;
            nameField.text = (what === "rename" || what === "setFormula") && win.sheet.columns[column] ? win.sheet.columns[column].name
                : what === "sheet" ? freeSheetName()
                : what === "renameSheet" ? win.sheet.name
                : what === "column" ? win.suggestedColumnName(at)
                : what === "plot" ? freePlotName()
                : what === "renamePlot" ? (win.plotNames[win.plotIndex] || "")
                : what === "plotTitle" ? (win.plotInfo.controls.title || "")
                : "";
            exprField.text = what === "plot" ? plotSheet()
                : what === "plotData" ? (win.plotInfo.controls.data || "")
                : "";
            plotKindRow.value = "line";
            if (what === "column" && !win.sheet.isConsts && !win.sheet.view && (win.sheet.why || "").length > 0)
                kind = "computed";
            formulaBox.checked = kind === "computed";
            frameBox.checked = false;
            generalBox.generalWanted = false;
            dataUrl = "";
            countBox.text = "5";
            problem.text = "";
            open();
        }

        // Focus is taken once the dialog is up: asked for any sooner, it is
        // lost to the dialog opening.
        onOpened: takeFocus()
        function takeFocus() {
            forceActiveFocus();
            if (kind === "setFormula" || kind === "plotData") {
                exprField.forceActiveFocus();
            } else if (counted) {
                countBox.forceActiveFocus();
                countBox.deselect();
                countBox.cursorPosition = countBox.text.length;
            } else {
                nameField.forceActiveFocus();
                nameField.selectAll();
            }
        }

        // Add the rows below the selection.
        function addRows() {
            var count = Number(countBox.text.trim());
            if (!Number.isInteger(count) || count < 1 || count > 10000)
                return "Enter a number of rows from 1 to 10000";
            win.insertRows(true, count);
            return "";
        }

        // What the number typed comes to, as the rows or columns it would
        // add are labelled in the sheet: "5 means 4..8" for rows, which are
        // numbered from 0 as the gutter has them, and "5 means D..H" for
        // columns. Blank while the number is not one that would be taken.
        readonly property string meaning: {
            var text = countBox.text.trim();
            var n = Number(text);
            if (!counted || text.length === 0 || !Number.isInteger(n) || n < 1)
                return "";
            if (kind === "rows") {
                if (n > 10000)
                    return "";
                var first = win.sheet.nrows === 0 ? 0 : win.selBottom + 1;
                return n + (n === 1 ? " means row " + first : " means " + first + ".." + (first + n - 1));
            }
            var have = win.sheet.columns.length;
            if (have + n > win.maxLetterColumns)
                return "";
            return n + (n === 1 ? " means column " + win.columnLetters(have)
                : " means " + win.columnLetters(have) + ".." + win.columnLetters(have + n - 1));
        }

        // Add the columns after the last, lettered on from it.
        function addLetterColumns() {
            var have = win.sheet.columns.length;
            var room = win.maxLetterColumns - have;
            var count = Number(countBox.text.trim());
            if (!Number.isInteger(count) || count < 1 || count > room)
                return "Enter a number of columns from 1 to " + room;
            var mark = file.undoMark();
            var problem = "";
            // At the end, so nothing marked moves.
            for (var k = 0; k < count && problem.length === 0; k++)
                problem = file.addColumn(win.tab, win.columnLetters(have + k));
            file.joinSince(mark);
            return problem;
        }

        function submit() {
            var message;
            var whole = win.selKind === "column";
            var all = win.selKind === "all";
            if (kind === "rows") {
                message = addRows();
            } else if (kind === "columns") {
                message = addLetterColumns();
            } else if (kind === "plot" || kind === "plotData" || kind === "plotTitle" || kind === "renamePlot") {
                var plot = win.plotNames[win.plotIndex] || "";
                if (kind === "plot") {
                    message = file.addPlot(nameField.text, plotKindRow.value, exprField.text);
                    if (message.length === 0) win.plotWant = nameField.text.trim();
                } else if (kind === "plotData") {
                    message = file.setPlotControl(plot, "data", exprField.text);
                } else if (kind === "plotTitle") {
                    message = file.setPlotControl(plot, "title", nameField.text);
                } else {
                    message = file.renamePlot(plot, nameField.text);
                    if (message.length === 0) win.plotWant = nameField.text.trim();
                }
                if (message.length === 0) {
                    win.plotProblem = "";
                    if (kind === "plot") win.showPlot = true;
                }
            } else if (kind === "sheet") {
                // A new sheet renumbers the tabs, so nothing stays marked.
                var formula = formulaBox.checked ? exprField.text : "";
                if (frameBox.checked)
                    message = dataUrl.toString().length === 0 ? "Choose a file"
                        : file.insertView(at < 0 ? win.snap.sheets.length : at, nameField.text, dataUrl);
                else {
                    var mark = file.undoMark();
                    message = at < 0 ? file.addSheet(nameField.text, formula)
                                     : file.insertSheet(at, nameField.text, formula);
                    // The new sheet is where it was put in.
                    if (message.length === 0 && generalBox.checked) {
                        var where = at < 0 ? win.snap.sheets.length - 1 : Math.min(at, win.snap.sheets.length - 1);
                        message = file.setSheetGeneral(where, true);
                    }
                    file.joinSince(mark);
                }
            } else {
                // New rows go at the end, and new columns at `at` or the end.
                win.keeping(win.sheet.nrows, at < 0 ? win.sheet.columns.length : at, function() {
                    message = kind === "rename" ? file.renameColumn(win.tab, column, nameField.text)
                        : kind === "renameSheet" ? file.renameSheet(win.tab, nameField.text)
                        : kind === "setFormula" ? file.setColumnAsFormula(win.tab, column, nameField.text, exprField.text)
                        : kind === "column" ? (at < 0 ? file.addColumn(win.tab, nameField.text)
                                                      : file.insertColumn(win.tab, at, nameField.text))
                        : kind === "computed" ? (at < 0 ? file.addComputed(win.tab, nameField.text, exprField.text)
                                                        : file.insertComputed(win.tab, at, nameField.text, exprField.text))
                        : kind === "function" ? file.addFunction(nameField.text, exprField.text)
                        : file.addConst(nameField.text, exprField.text);
                });
            }
            if (message.length > 0) {
                problem.text = message;
                return false;
            }
            if (kind === "sheet") {
                win.switchTab(at < 0 ? win.snap.sheets.length - 1 : Math.min(at, win.snap.sheets.length - 1));
                // Put in beside a whole sheet, it is selected as that was.
                if (at >= 0 && all)
                    win.selectAll();
            }
            // A column put in beside whole columns is selected as they were.
            else if (at >= 0 && whole)
                win.selectLine(false, at, false);
            return true;
        }

        // Close on success; otherwise stay open, on the field to correct.
        function tryAccept() {
            if (submit()) {
                accept();
                return;
            }
            if (counted) {
                countBox.forceActiveFocus();
                countBox.selectAll();
            } else if (!exprField.activeFocus) {
                nameField.forceActiveFocus();
                nameField.selectAll();
            }
        }

        onClosed: grid.forceActiveFocus()

        contentItem: ColumnLayout {
            spacing: 6
            // How many rows, typed.
            TextField {
                id: countBox
                visible: promptDialog.counted
                Layout.fillWidth: true
                validator: IntValidator { bottom: 1; top: 10000 }
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onAccepted: promptDialog.tryAccept()
            }
            // What that number comes to, in the labels the sheet shows.
            Label {
                visible: promptDialog.counted && promptDialog.meaning.length > 0
                Layout.fillWidth: true
                text: promptDialog.meaning
                color: win.mutedColor
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.noteSize
            }
            TextField {
                id: nameField
                visible: !promptDialog.counted && promptDialog.kind !== "plotData"
                focus: true
                Layout.fillWidth: true
                placeholderText: promptDialog.kind === "function" ? "Name(a, b)"
                    : promptDialog.kind === "plotTitle" ? "Title" : "Name"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onTextEdited: if (["column", "computed", "rename", "setFormula"].indexOf(promptDialog.kind) >= 0)
                    win.underscoreSpaces(nameField)
                onAccepted: promptDialog.needsExpr ? exprField.forceActiveFocus() : promptDialog.tryAccept()
            }
            // A plot is of a kind.
            Flow {
                id: plotKindRow
                visible: promptDialog.kind === "plot"
                Layout.fillWidth: true
                Layout.maximumWidth: 480
                property string value: "line"
                spacing: 4
                Repeater {
                    model: ["line", "bar", "pie", "candle", "scatter", "area", "stacked", "step", "histogram", "box", "heatmap", "waterfall", "bubble", "donut", "hbar", "hstacked", "contour"]
                    RadioButton {
                        required property string modelData
                        text: modelData
                        checked: plotKindRow.value === modelData
                        onClicked: plotKindRow.value = modelData
                        font.family: win.font.family
                        font.features: win.font.features
                        font.pixelSize: win.dialogSize
                    }
                }
            }
            // A column is of data, or of a formula: the one prompt asks
            // for either.
            CheckBox {
                id: formulaBox
                visible: promptDialog.kind === "column" || promptDialog.kind === "computed"
                    || promptDialog.kind === "sheet"
                text: "Formula"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onToggled: {
                    if (!checked && promptDialog.formulaOnly) {
                        checked = true;
                        problem.text = "A column of a file's sheet must be a formula: its data is read-only";
                        return;
                    }
                    // A sheet keeps its kind: it is one sheet either way,
                    // with rows of its own or a view of another's.
                    if (promptDialog.kind !== "sheet")
                        promptDialog.kind = checked ? "computed" : "column";
                    if (checked) {
                        frameBox.checked = false;
                        exprField.forceActiveFocus();
                    }
                }
            }
            // A sheet may be a dataframe: its rows read from a Parquet or CSV file.
            CheckBox {
                id: frameBox
                visible: promptDialog.kind === "sheet"
                text: "Dataframe"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onToggled: {
                    if (checked) {
                        formulaBox.checked = false;
                        frameDialog.open();
                    }
                }
            }
            // `sheet Name[general]`: its columns that take it are shown by
            // `general`. A sheet of formulas or a dataframe has none to say.
            CheckBox {
                id: generalBox
                visible: promptDialog.kind === "sheet"
                enabled: !formulaBox.checked && !frameBox.checked
                checked: enabled && generalWanted
                property bool generalWanted: false
                text: "Format[general]"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onToggled: generalWanted = checked
            }
            Label {
                Layout.fillWidth: true
                visible: promptDialog.kind === "sheet" && frameBox.checked && promptDialog.dataUrl.toString().length > 0
                text: promptDialog.dataUrl.toString().split("/").pop()
                elide: Text.ElideLeft
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.noteSize
            }
            Label {
                Layout.fillWidth: true
                visible: promptDialog.kind === "setFormula"
                text: "The column's data is replaced by the formula, one formula for every row. Undo brings it back."
                wrapMode: Text.Wrap
                color: win.mutedColor
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.noteSize
            }
            TextField {
                id: exprField
                Layout.fillWidth: true
                visible: promptDialog.needsExpr
                placeholderText: promptDialog.kind === "computed" || promptDialog.kind === "setFormula" ? "Formula, e.g. = Revenue - Cost"
                    : promptDialog.kind === "sheet" ? "Expression, e.g. Sales |> head(3)"
                    : promptDialog.kind === "plot" || promptDialog.kind === "plotData" ? "Data: a sheet, e.g. Readings |> select(Time, Value)"
                    : promptDialog.kind === "function" ? "Expression, e.g. (a - b) / a"
                    : "Expression, e.g. 20%"
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                onAccepted: promptDialog.tryAccept()
            }
            // Selectable, to be copied.
            TextEdit {
                id: problem
                Layout.fillWidth: true
                visible: text.length > 0
                readOnly: true
                selectByMouse: true
                selectionColor: win.accentColor
                color: win.errorColor
                wrapMode: TextEdit.Wrap
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.noteSize
            }
        }
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: problemsDialog
        anchors.centerIn: parent
        modal: true
        width: Math.min(win.width - 80, 760)
        title: "Problems"
        onClosed: grid.forceActiveFocus()
        // The text takes the keys: it is all one, to be selected and copied.
        focus: true
        onOpened: {
            problemsText.deselect();
            problemsText.forceActiveFocus();
        }
        function allText() {
            var lines = [];
            for (var i = 0; i < win.snap.problems.length; i++)
                lines.push("line " + win.snap.problems[i].line + ": " + win.snap.problems[i].message);
            return lines.join("\n");
        }
        // A problem a cell holds is a link to it.
        function richText() {
            return win.snap.problems.map(function(item, i) {
                var line = ("line " + item.line + ": " + item.message)
                    .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");
                if (item.sheet >= 0)
                    line = "<a href=\"" + i + "\" style=\"color:" + win.textColor + "; text-decoration:none\">" + line + "</a>";
                return "<p style=\"white-space:pre-wrap; margin:0 0 8px 0\">" + line + "</p>";
            }).join("");
        }
        // With nothing selected, Ctrl+C copies every problem.
        Shortcut {
            sequence: "Ctrl+C"
            enabled: problemsDialog.visible
            onActivated: {
                if (problemsText.selectedText.length > 0)
                    problemsText.copy();
                else
                    clipboard.put(problemsDialog.allText());
            }
        }
        contentItem: Flickable {
            id: problemsView
            implicitHeight: Math.min(problemsText.implicitHeight, 360)
            contentHeight: problemsText.implicitHeight
            clip: true
            // A drag selects the text; the wheel scrolls.
            interactive: false
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {}
            WheelHandler {
                target: null
                onWheel: function(event) {
                    var view = problemsView;
                    var by = event.pixelDelta.y || event.angleDelta.y / 2;
                    view.contentY = Math.max(0, Math.min(view.contentHeight - view.height, view.contentY - by));
                }
            }
            TextEdit {
                id: problemsText
                width: parent.width
                readOnly: true
                selectByMouse: true
                selectionColor: win.accentColor
                textFormat: TextEdit.RichText
                text: problemsDialog.visible ? problemsDialog.richText() : ""
                color: win.textColor
                wrapMode: TextEdit.Wrap
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.noteSize
                onLinkActivated: function(link) {
                    var item = win.snap.problems[parseInt(link)];
                    problemsDialog.close();
                    win.goToProblem(item);
                }
                HoverHandler {
                    cursorShape: problemsText.hoveredLink.length > 0 ? Qt.PointingHandCursor : Qt.IBeamCursor
                }
            }
        }
        footer: DialogButtonBox {
            Button {
                text: "Copy all"
                flat: true
                DialogButtonBox.buttonRole: DialogButtonBox.ActionRole
                onClicked: clipboard.put(problemsDialog.allText())
            }
            Button {
                text: "Close"
                flat: true
                DialogButtonBox.buttonRole: DialogButtonBox.RejectRole
            }
        }
    }

    // The function directory: every function by category, with a search.
    Dialog {
        font.pixelSize: win.dialogSize
        id: functionsDialog
        anchors.centerIn: parent
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        Shortcut { sequence: "Esc"; enabled: functionsDialog.visible; onActivated: functionsDialog.close() }
        width: Math.min(win.width - 60, 720)
        height: Math.min(win.height - 60, 640)
        title: "Functions"
        standardButtons: Dialog.Close
        property var all: []
        // Headings and functions in one list: a heading has no `name`.
        property var shown: []
        property string copied: ""
        // The categories closed with their caret; a search shows them all.
        property var closed: ({})

        function toggle(category) {
            var c = Object.assign({}, closed);
            c[category] = !c[category];
            closed = c;
            refresh();
        }

        // Whether every category is closed with its caret.
        readonly property bool allClosed: {
            for (var i = 0; i < all.length; i++) {
                if (!closed[all[i].category])
                    return false;
            }
            return all.length > 0;
        }

        // Close every category, or open them all where all are closed.
        function toggleAll() {
            var c = {};
            if (!allClosed) {
                for (var i = 0; i < all.length; i++)
                    c[all[i].category] = true;
            }
            closed = c;
            refresh();
            functionsView.positionViewAtBeginning();
        }

        function refresh() {
            var words = searchField.text.toLowerCase().split(" ").filter(function(w) { return w.length > 0; });
            var out = [];
            var category = "";
            for (var i = 0; i < all.length; i++) {
                var f = all[i];
                var text = (f.name + " " + f.category + " " + f.usage + " " + f.summary + " " + f.code).toLowerCase();
                if (!words.every(function(w) { return text.indexOf(w) >= 0; }))
                    continue;
                if (f.category !== category) {
                    category = f.category;
                    out.push({ category: category, about: f.about });
                }
                if (words.length === 0 && closed[category])
                    continue;
                out.push(f);
            }
            shown = out;
        }

        onOpened: {
            // Read afresh each time: the file's own functions come and go.
            all = JSON.parse(file.functionsJson());
            copied = "";
            closed = {};
            searchField.text = "";
            refresh();
            searchField.forceActiveFocus();
        }
        onClosed: grid.forceActiveFocus()

        contentItem: ColumnLayout {
            spacing: 8
            Label {
                Layout.fillWidth: true
                text: file.functionsIntro()
                wrapMode: Text.Wrap
                color: win.mutedColor
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.fineSize
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                // The master caret, as the pickers have it: a box before the
                // search that closes every category, or opens them all where
                // all are closed. A search shows every category, so it does
                // nothing while one is typed.
                Rectangle {
                    id: fnMasterCaret
                    readonly property bool active: searchField.text.trim() === ""
                    implicitWidth: searchField.implicitHeight
                    implicitHeight: searchField.implicitHeight
                    Layout.alignment: Qt.AlignVCenter
                    radius: 2
                    opacity: active ? 1 : 0.4
                    color: fnCaretMouse.containsMouse && active
                        ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.08) : "transparent"
                    border.color: win.lineColor
                    Text {
                        anchors.centerIn: parent
                        text: functionsDialog.allClosed && fnMasterCaret.active ? "\u25B8" : "\u25BE"
                        color: win.textColor
                        font.family: win.font.family
                        font.features: win.font.features
                        font.pixelSize: win.smallSize
                    }
                    MouseArea {
                        id: fnCaretMouse
                        anchors.fill: parent
                        hoverEnabled: true
                        enabled: fnMasterCaret.active
                        onClicked: {
                            functionsDialog.toggleAll();
                            searchField.forceActiveFocus();
                        }
                    }
                }
                TextField {
                    id: searchField
                    Layout.fillWidth: true
                    placeholderText: "Search, e.g. sqrt, date, zone"
                    font.family: win.font.family
                    font.features: win.font.features
                    font.pixelSize: win.dialogSize
                    onTextChanged: functionsDialog.refresh()
                    Keys.onEscapePressed: functionsDialog.close()
                }
            }
            ListView {
                id: functionsView
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                model: functionsDialog.shown.length
                ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                // The wheel scrolls the list, three lines a notch.
                WheelHandler {
                    onWheel: (event) => {
                        var step = event.pixelDelta.y !== 0 ? event.pixelDelta.y
                            : event.angleDelta.y / 120 * 3 * win.dialogSize * 1.5;
                        var bottom = functionsView.originY + functionsView.contentHeight - functionsView.height;
                        functionsView.contentY = Math.max(functionsView.originY,
                            Math.min(bottom, functionsView.contentY - step));
                        event.accepted = true;
                    }
                }
                delegate: Item {
                    id: entry
                    required property int index
                    readonly property var item: functionsDialog.shown[index] || ({})
                    readonly property bool heading: !item.name
                    width: ListView.view.width - 12
                    height: heading ? headingBody.implicitHeight + 16 : body.implicitHeight + 12

                    Column {
                        id: headingBody
                        visible: entry.heading
                        anchors.bottom: parent.bottom
                        anchors.bottomMargin: 4
                        width: parent.width
                        spacing: 2
                        Text {
                            // The caret says whether the category is open.
                            text: (functionsDialog.closed[entry.item.category] && searchField.text.trim() === ""
                                ? "\u25B8 " : "\u25BE ") + (entry.item.category || "")
                            color: win.accentColor
                            font.family: win.font.family
                            font.features: win.font.features
                            font.pixelSize: win.dialogSize
                            font.bold: true
                        }
                        Text {
                            width: parent.width
                            visible: text.length > 0
                            text: entry.item.about || ""
                            color: win.mutedColor
                            wrapMode: Text.Wrap
                            font.family: win.font.family
                            font.features: win.font.features
                            font.pixelSize: win.fineSize
                        }
                    }
                    Rectangle {
                        visible: !entry.heading
                        anchors.fill: parent
                        radius: 4
                        color: entryArea.containsMouse
                            ? Qt.rgba(win.textColor.r, win.textColor.g, win.textColor.b, 0.07) : "transparent"
                    }
                    Column {
                        id: body
                        visible: !entry.heading
                        anchors.verticalCenter: parent.verticalCenter
                        x: 8
                        width: parent.width - 16
                        spacing: 2
                        Text {
                            width: parent.width - (entry.item.category === "Custom" ? deleteLink.width + 8 : 0)
                            text: (entry.item.usage || "")
                                + (functionsDialog.copied === entry.item.name ? "   copied" : "")
                            color: win.textColor
                            font.family: win.font.family
                            font.features: win.font.features
                            font.pixelSize: win.dialogSize
                            elide: Text.ElideRight
                        }
                        // The expression a function of the file's own stands for.
                        Text {
                            width: parent.width
                            visible: text.length > 0
                            text: entry.item.code || ""
                            color: win.accentColor
                            wrapMode: Text.Wrap
                            font.family: win.font.family
                            font.features: win.font.features
                            font.pixelSize: win.noteSize
                        }
                        Text {
                            width: parent.width
                            visible: text.length > 0
                            text: entry.item.summary || ""
                            color: win.mutedColor
                            wrapMode: Text.Wrap
                            font.family: win.font.family
                            font.features: win.font.features
                            font.pixelSize: win.fineSize
                        }
                    }
                    // A function of the file's own can be taken out of it.
                    Text {
                        id: deleteLink
                        visible: !entry.heading && entry.item.category === "Custom"
                        z: 2
                        anchors.right: parent.right
                        anchors.rightMargin: 8
                        anchors.top: body.top
                        text: "Delete"
                        color: deleteArea.containsMouse ? win.errorColor : win.mutedColor
                        font.family: win.font.family
                        font.features: win.font.features
                        font.pixelSize: win.fineSize
                        MouseArea {
                            id: deleteArea
                            anchors.fill: parent
                            anchors.margins: -4
                            hoverEnabled: true
                            cursorShape: Qt.PointingHandCursor
                            onClicked: {
                                win.notice = file.deleteFunction(entry.item.name);
                                functionsDialog.all = JSON.parse(file.functionsJson());
                                functionsDialog.refresh();
                            }
                        }
                    }
                    MouseArea {
                        id: entryArea
                        anchors.fill: parent
                        hoverEnabled: true
                        cursorShape: entry.heading ? Qt.PointingHandCursor : Qt.ArrowCursor
                        // Click a heading to open or close it, a function to
                        // copy the usage, ready to paste into a formula.
                        onClicked: {
                            if (entry.heading) {
                                functionsDialog.toggle(entry.item.category);
                                return;
                            }
                            clipboard.put(entry.item.usage);
                            functionsDialog.copied = entry.item.name;
                        }
                    }
                }
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 8
                Label {
                    Layout.fillWidth: true
                    text: functionsDialog.shown.length === 0 ? "No function matches."
                        : "Click a function to copy it."
                    color: win.mutedColor
                    font.family: win.font.family
                    font.features: win.font.features
                    font.pixelSize: win.fineSize
                }
                Button {
                    text: "+ Custom function"
                    flat: true
                    font.family: win.font.family
                    font.features: win.font.features
                    font.pixelSize: win.dialogSize
                    onClicked: {
                        functionsDialog.close();
                        promptDialog.ask("function");
                    }
                }
            }
        }
    }

    Dialog {
        font.pixelSize: win.dialogSize
        id: helpDialog
        anchors.centerIn: parent
        modal: true
        focus: true
        closePolicy: Popup.CloseOnEscape | Popup.CloseOnPressOutside
        Shortcut { sequence: "Esc"; enabled: helpDialog.visible; onActivated: helpDialog.close() }
        width: 560
        title: "Keyboard shortcuts"
        standardButtons: Dialog.Close
        onClosed: grid.forceActiveFocus()
        // No taller than the window: the list scrolls when it does not fit.
        height: Math.min(implicitHeight, win.height - 40)
        contentItem: Flickable {
            implicitHeight: helpText.implicitHeight
            contentHeight: helpText.implicitHeight
            clip: true
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
            // Selectable, to be copied: Ctrl+C copies what is selected, or
            // all of it.
            TextEdit {
                id: helpText
                readOnly: true
                selectByMouse: true
                selectByKeyboard: true
                focus: true
                color: win.textColor
                selectionColor: win.accentColor
                Keys.onPressed: function(event) {
                    if ((event.modifiers & Qt.ControlModifier) && event.key === Qt.Key_C) {
                        if (selectedText.length === 0)
                            selectAll();
                        copy();
                        event.accepted = true;
                    }
                }
                font.family: win.font.family
                font.features: win.font.features
                font.pixelSize: win.dialogSize
                text: file.helpText()
            }
        }
    }
}
