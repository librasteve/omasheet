// Copyright (c) 2026 Stephen Roe

// The page in the preview pane. It is a file of its own, loaded only when a
// page is asked for, so that the app runs where Qt has no web view.
import QtQuick
import QtWebView

WebView {
    property string page: ""
    url: page
}
