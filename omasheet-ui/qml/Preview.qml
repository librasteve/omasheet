// Copyright (c) 2026 Stephen Roe

// The page in the preview pane. It is a file of its own, loaded only when a
// page is asked for, so that the app runs where Qt has no web view.
import QtQuick
import QtWebView

WebView {
    id: view
    property string page: ""
    // A page given as text, a report: drawn again where it was scrolled to.
    property string html: ""
    property bool drawn: false
    // Whether a report has been painted: a web view is white until it has,
    // which flashes on a dark theme, so it is kept out of sight until then.
    property bool painted: false
    // A moment after the load, for the page to reach the screen.
    property Timer paint: Timer { interval: 80; onTriggered: view.painted = true }
    property real kept: 0
    url: page
    onHtmlChanged: {
        if (html.length === 0) {
            drawn = false;
            painted = false;
        } else if (!drawn) {
            loadHtml(html);
        } else {
            runJavaScript("window.scrollY", function(y) {
                view.kept = y || 0;
                view.loadHtml(view.html);
            });
        }
    }
    onLoadingChanged: function(request) {
        if (html.length === 0 || request.status === WebView.LoadStartedStatus)
            return;
        paint.start();
        if (request.status !== WebView.LoadSucceededStatus)
            return;
        drawn = true;
        runJavaScript("window.scrollTo(0, " + kept + ")");
    }
}
