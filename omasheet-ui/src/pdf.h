// Copyright (c) 2026 Stephen Roe

#pragma once

#include <QtCore/QString>

// Write a report's HTML page to `path` as a PDF on A4 paper. False where the
// file cannot be written.
bool write_pdf(const QString &html, const QString &path);
