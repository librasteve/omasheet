// Copyright (c) 2026 Stephen Roe

#include "pdf.h"

#include <QBuffer>
#include <QImage>
#include <QImageReader>
#include <QPageSize>
#include <QPdfWriter>
#include <QRegularExpression>
#include <QSaveFile>
#include <QTextDocument>
#include <QUrl>

bool write_pdf(const QString &html, const QString &path) {
  QTextDocument document;
  QString page = html;

  // The page's own style is for a browser.
  static const QRegularExpression style(
      QStringLiteral("<style>.*?</style>"),
      QRegularExpression::DotMatchesEverythingOption);
  page.remove(style);
  page.replace(QStringLiteral("<table>"),
               QStringLiteral("<table border=\"1\" cellspacing=\"0\" "
                              "cellpadding=\"4\" style=\"margin-top: 10px; "
                              "margin-bottom: 10px\">"));

  // Qt's text does not draw a plot's SVG: each goes in as a picture of it,
  // at twice its size so that it prints sharply.
  static const QRegularExpression drawing(
      QStringLiteral("<svg\\b.*?</svg>"),
      QRegularExpression::DotMatchesEverythingOption);
  int count = 0;
  for (auto found = drawing.match(page); found.hasMatch();
       found = drawing.match(page)) {
    QByteArray svg = found.captured()
                         .replace(QStringLiteral("currentColor"),
                                  QStringLiteral("#000000"))
                         .toUtf8();
    QBuffer buffer(&svg);
    buffer.open(QIODevice::ReadOnly);
    QImageReader reader(&buffer, "svg");
    const QSize size = reader.size();
    reader.setScaledSize(size * 2);
    const QString name = QStringLiteral("plot%1").arg(count++);
    document.addResource(QTextDocument::ImageResource, QUrl(name),
                         reader.read());
    page.replace(found.capturedStart(), found.capturedLength(),
                 QStringLiteral("<p><img src=\"%1\" width=\"%2\"></p>")
                     .arg(name)
                     .arg(qMin(size.width(), 620)));
  }
  document.setHtml(page);

  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  {
    QPdfWriter writer(&file);
    writer.setPageSize(QPageSize(QPageSize::A4));
    document.print(&writer);
  }
  return file.commit();
}
