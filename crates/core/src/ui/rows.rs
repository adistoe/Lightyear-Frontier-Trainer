//! Draws the tables: rows like the lists of the game and the column titles.

use windows_sys::Win32::Foundation::{LRESULT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    DRAW_TEXT_FORMAT, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, HDC,
};
use windows_sys::Win32::UI::Controls::{
    CDDS_ITEMPREPAINT, CDDS_POSTPAINT, CDDS_PREPAINT, CDIS_HOT, CDRF_DODEFAULT,
    CDRF_NOTIFYITEMDRAW, CDRF_NOTIFYPOSTPAINT, CDRF_SKIPDEFAULT, HDF_CENTER, HDF_JUSTIFYMASK,
    HDF_RIGHT, HEADER_CONTROL_FORMAT_FLAGS, NMLVCUSTOMDRAW, WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_ERASEBKGND, WM_MOUSEMOVE, WM_PAINT, WM_PRINTCLIENT,
};

use super::drawing::track_mouse;
use super::sorting::Column;
use super::{Ui, editing, theme, with_ui};
use crate::win::common_controls::Message;
use crate::win::gdi::{Canvas, paint_window, shrink};
use crate::win::list::headings;
use crate::win::{List, Window};

fn text_format(format: HEADER_CONTROL_FORMAT_FLAGS) -> DRAW_TEXT_FORMAT {
    let side = match format & HDF_JUSTIFYMASK {
        HDF_RIGHT => DT_RIGHT,
        HDF_CENTER => DT_CENTER,
        _ => DT_LEFT,
    };
    side | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS
}

impl Ui {
    /// Draws the rows of a table and the empty area below them instead of Windows.
    pub fn draw_table(&self, table: List, draw: &NMLVCUSTOMDRAW) -> LRESULT {
        let canvas = Canvas(draw.nmcd.hdc);
        let result = match draw.nmcd.dwDrawStage {
            CDDS_PREPAINT => CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT,
            CDDS_ITEMPREPAINT => {
                let row = draw.nmcd.dwItemSpec;
                self.draw_row(table, canvas, row, draw.nmcd.uItemState & CDIS_HOT != 0);
                CDRF_SKIPDEFAULT
            }
            CDDS_POSTPAINT => {
                let mut rest = table.client_rect();
                rest.top = match table.len().checked_sub(1) {
                    Some(last) => table.row_rect(last).bottom,
                    None => table.header().client_rect().bottom,
                };
                if rest.top < rest.bottom {
                    canvas.fill(rest, &self.theme.card);
                }
                CDRF_DODEFAULT
            }
            _ => CDRF_DODEFAULT,
        };
        result as LRESULT
    }

    fn draw_row(&self, table: List, canvas: Canvas, row: usize, is_hot: bool) {
        let line = table.row_rect(row);
        let whole = RECT {
            left: 0,
            right: table.client_rect().right,
            ..line
        };
        let bar = RECT {
            bottom: line.bottom - self.s(2),
            ..whole
        };
        let is_inventory = table.0 == self.controls.inventory.0;
        let item = self.inventory.row(row).filter(|_| is_inventory);
        let is_missing = item.as_ref().is_some_and(|item| !item.is_owned());
        let color = match (is_missing, is_hot) {
            _ if table.is_selected(row) => theme::ROW_SELECTED,
            (true, true) => theme::ROW_MISSING_HOT,
            (true, false) => theme::ROW_MISSING,
            (false, true) => theme::ROW_HOT,
            (false, false) => theme::ROW,
        };
        canvas.fill(whole, &self.theme.card);
        canvas.fill_color(bar, color);
        let _font = canvas.select(&self.theme.font);
        canvas.set_transparent();
        if let Some(item) = &item {
            let is_edited = self.inventory.editing.is_open_for(item.key);
            self.paint_field(canvas, self.amount_box(row), is_edited);
        }
        for (index, heading) in headings(table.header()).enumerate() {
            let cell = RECT {
                left: line.left + heading.rect.left,
                right: line.left + heading.rect.right,
                ..bar
            };
            if cell.right <= cell.left {
                continue;
            }
            if item.is_some() && index == editing::DELETE {
                if !is_missing {
                    self.draw_cross(canvas, cell, theme::GOLD);
                }
                continue;
            }
            canvas.set_text_color(match index {
                editing::AMOUNT if is_missing => theme::GOLD,
                _ if is_missing => theme::MUTED,
                _ => theme::TEXT,
            });
            let area = shrink(cell, self.s(8), 0);
            canvas.text_in(area, &table.cell(row, index), text_format(heading.format));
        }
    }

    /// Whether a click on the titles sorts the table.
    fn is_sortable(&self, header: Window) -> bool {
        header == self.controls.inventory.header()
    }

    fn set_hot_title(&self, header: Window, title: Option<usize>) {
        if self.is_sortable(header) && self.hot_title.replace(title) != title {
            header.invalidate();
            track_mouse(header);
        }
    }

    fn paint_table_head(&self, header: Window, canvas: Canvas) {
        canvas.fill(header.client_rect(), &self.theme.card);
        let _font = canvas.select(&self.theme.font);
        canvas.set_transparent();
        for (index, heading) in headings(header).enumerate() {
            let is_hot = self.is_sortable(header) && self.hot_title.get() == Some(index);
            if is_hot {
                canvas.fill_color(heading.rect, theme::CARD_HOT);
            }
            canvas.set_text_color(if is_hot { theme::TEXT } else { theme::GOLD });
            let area = shrink(heading.rect, self.s(8), 0);
            canvas.text_in(area, &heading.text, text_format(heading.format));
        }
    }
}

/// The messages of the header of a table.
pub fn on_table_head(message: Message) -> Option<LRESULT> {
    let header = message.window;
    match message.id {
        WM_MOUSEMOVE => {
            let x = i32::from(message.lparam as u16 as i16);
            let title = headings(header)
                .take(Column::ALL.len())
                .position(|heading| (heading.rect.left..heading.rect.right).contains(&x));
            with_ui(|ui| ui.set_hot_title(header, title));
            None
        }
        WM_MOUSELEAVE => {
            with_ui(|ui| ui.set_hot_title(header, None));
            None
        }
        WM_ERASEBKGND => Some(1),
        WM_PRINTCLIENT => {
            with_ui(|ui| ui.paint_table_head(header, Canvas(message.wparam as HDC)));
            Some(0)
        }
        WM_PAINT => with_ui(|ui| {
            paint_window(header, |canvas| ui.paint_table_head(header, canvas));
            0
        }),
        _ => None,
    }
}
