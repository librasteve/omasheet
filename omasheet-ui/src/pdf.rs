// Copyright (c) 2026 Stephen Roe

//! A report written as a PDF, by Qt's text layout, in C++.

#[cxx::bridge]
mod ffi {
    unsafe extern "C++" {
        include!("pdf.h");

        type QString = cxx_qt_lib::QString;
        fn write_pdf(html: &QString, path: &QString) -> bool;
    }
}

/// Write the HTML page `html` to `path` as a PDF.
pub fn write(html: &str, path: &str) -> bool {
    ffi::write_pdf(
        &cxx_qt_lib::QString::from(html),
        &cxx_qt_lib::QString::from(path),
    )
}
