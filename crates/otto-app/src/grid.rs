//! The multivariable data table editor: a virtualized spreadsheet grid.
//!
//! Click selects, double-click / Enter / typing edits, Tab and arrows move,
//! Delete clears, Ctrl+C / Ctrl+V copy and paste blocks (tab-separated, e.g. from Excel).

use iced::widget::{button, column, container, mouse_area, row, scrollable, space, text, text_input, Row};
use iced::{Alignment, Fill, Length};

use otto_core::{Column, ColumnKind, ColumnType, DataTable};
use otto_engine::{AddColumnArgs, AddRowsArgs, Command};

use crate::app::{App, Message, CELL_EDITOR, GRID_COLUMNS, GRID_SCROLL, HEADER_EDITOR, ROW_HEIGHT};
use crate::icons::{icon, Icon};
use crate::style;
use crate::view::{caption, El};

const ROW_HEADER_W: f32 = 46.0;

/// The columns whose cells can be seen, and the pixel width standing in for those scrolled
/// off each side. A table is as wide as it is long, and every visible row was built out of
/// every column, so a wide table cost as much per frame as a long one did before the rows
/// were windowed. `None` for the viewport means nothing is known yet and nothing is culled,
/// which is what the first frame sees; either way the widths add up to the same total, so
/// the columns sit where they did.
fn visible_columns(widths: &[f32], scroll_x: f32, view_w: Option<f32>) -> (usize, usize, f32, f32) {
    let Some(view_w) = view_w else { return (0, widths.len(), 0.0, 0.0) };
    // The row header is pinned to the left of each row, so the cells start after it.
    let left_edge = (scroll_x - ROW_HEADER_W).max(0.0);
    let right_edge = left_edge + view_w;
    let (mut first, mut last) = (widths.len(), widths.len());
    let (mut before, mut after) = (0.0, 0.0);
    let mut x = 0.0;
    for (i, w) in widths.iter().enumerate() {
        let shown = x + w > left_edge && x < right_edge;
        if shown {
            if first == widths.len() {
                first = i;
            }
            last = i + 1;
        } else if first == widths.len() {
            before += w;
        } else {
            after += w;
        }
        x += w;
    }
    if first == widths.len() {
        return (0, 0, before, 0.0);
    }
    (first, last, before, after)
}

pub fn column_width(c: &Column) -> f32 {
    (c.name.chars().count() as f32 * 7.6 + 46.0).clamp(92.0, 240.0)
}

fn kind_color(t: ColumnType) -> iced::Color {
    match t {
        ColumnType::Numeric => iced::Color::from_rgb8(0x79, 0xC0, 0xFF),
        ColumnType::Percentage => iced::Color::from_rgb8(0x6E, 0xD6, 0xC0),
        ColumnType::Date | ColumnType::Time => iced::Color::from_rgb8(0xB9, 0xA6, 0xF0),
        ColumnType::Categorical => iced::Color::from_rgb8(0xF0, 0xB7, 0x2F),
        ColumnType::Text => iced::Color::from_rgb8(0xA5, 0xA9, 0xB1),
    }
}

pub fn view<'a>(app: &'a App, t: &'a DataTable) -> El<'a> {
    let widths: Vec<f32> = t.columns.iter().map(column_width).collect();
    let total_w = ROW_HEADER_W + widths.iter().sum::<f32>() + 44.0;

    // Header (stays put while rows scroll): click highlights, double-click renames.
    let (cfirst, clast, cpad_l, cpad_r) = visible_columns(&widths, app.grid.scroll_x, app.grid.view_w);
    let mut header = Row::new().push(container(space()).width(ROW_HEADER_W).height(ROW_HEIGHT + 4.0).style(style::row_header));
    header = header.push(space().width(cpad_l));
    for (ci, c) in t.columns.iter().enumerate().take(clast).skip(cfirst) {
        let selected = app.grid.highlight.contains(&ci);
        let el: El = match &app.grid.header_edit {
            Some((ec, buf)) if *ec == ci => text_input("Column name", buf)
                .id(HEADER_EDITOR)
                .on_input(Message::HeaderInput)
                .on_submit(Message::HeaderSubmit)
                .size(13)
                .padding([6, 7])
                .width(widths[ci])
                .style(style::cell_editor)
                .into(),
            _ => {
                let cell = container(
                    row![
                        text(c.name.clone()).size(13),
                        space::horizontal(),
                        text(c.column_type().badge()).size(11).color(kind_color(c.column_type())),
                    ]
                    .align_y(Alignment::Center),
                )
                .width(widths[ci])
                .height(ROW_HEIGHT + 4.0)
                .padding([4, 8])
                .align_y(Alignment::Center)
                .style(style::header_cell(selected));
                mouse_area(cell)
                    .on_press(Message::SelectColumn(ci))
                    .on_enter(Message::DragOverColumn(ci))
                    .on_double_click(Message::HeaderDoubleClicked(ci))
                    .into()
            }
        };
        header = header.push(el);
    }
    header = header.push(space().width(cpad_r));
    let add_col = button(icon(Icon::Plus, 14.0, style::MUTED))
        .padding([6, 12])
        .style(style::tool)
        .on_press(Message::Cmd(Command::TableAddColumn(AddColumnArgs {
            table: Some(t.id.clone()),
            name: t.unique_column_name(&format!("Column {}", t.ncols() + 1)),
            kind: ColumnKind::Numeric,
            at: None,
            values: Vec::new(),
        })));
    header = header.push(crate::view::tip(add_col, "Add a column"));

    // Visible rows only.
    let first = ((app.grid.scroll_y / ROW_HEIGHT).floor() as usize).saturating_sub(4);
    let visible = (app.grid.view_h / ROW_HEIGHT).ceil() as usize + 8;
    let last = (first + visible).min(t.nrows);
    let mut body = column![space().height(first as f32 * ROW_HEIGHT)];
    for r in first..last {
        let alt = r % 2 == 1;
        let row_selected = app.grid.rows.contains(&r);
        let head = container(text((r + 1).to_string()).size(11.5))
            .width(ROW_HEADER_W)
            .height(ROW_HEIGHT)
            .padding([4, 6])
            .align_x(Alignment::End)
            .align_y(Alignment::Center)
            .style(style::row_header_cell(row_selected));
        let mut line = Row::new().push(mouse_area(head).on_press(Message::SelectRow(r)).on_enter(Message::DragOverRow(r)));
        line = line.push(space().width(cpad_l));
        for (ci, c) in t.columns.iter().enumerate().take(clast).skip(cfirst) {
            let selected = app.grid.sel == Some((r, ci));
            let w = widths[ci];
            let el: El = match (&app.grid.editing, selected) {
                (Some(buf), true) => text_input("", buf)
                    .id(CELL_EDITOR)
                    .on_input(Message::CellInput)
                    .on_submit(Message::CellSubmit)
                    .size(13)
                    .padding([4, 7])
                    .width(w)
                    .style(style::cell_editor)
                    .into(),
                _ => {
                    let value = text(c.display(r)).size(13).wrapping(iced::widget::text::Wrapping::None);
                    let cell = container(value)
                        .width(w)
                        .height(ROW_HEIGHT)
                        .padding([4, 8])
                        .align_y(Alignment::Center)
                        .align_x(if c.kind() == ColumnKind::Numeric { Alignment::End } else { Alignment::Start })
                        .clip(true);
                    let cell = if !selected && (row_selected || app.grid.highlight.contains(&ci)) {
                        cell.style(style::highlighted_cell(alt))
                    } else {
                        cell.style(style::cell(selected, alt))
                    };
                    mouse_area(cell).on_press(Message::CellClicked(r, ci)).on_double_click(Message::CellDoubleClicked(r, ci)).into()
                }
            };
            line = line.push(el);
        }
        line = line.push(space().width(cpad_r));
        body = body.push(line);
    }
    body = body.push(space().height((t.nrows - last) as f32 * ROW_HEIGHT));
    let add_rows = button(row![icon(Icon::Plus, 12.0, style::MUTED), caption("Add 10 rows")].spacing(6).align_y(Alignment::Center))
        .padding([6, 10])
        .style(style::tool)
        .on_press(Message::Cmd(Command::TableAddRows(AddRowsArgs { table: Some(t.id.clone()), count: 10, at: None })));
    body = body.push(container(add_rows).padding([6, 0]));

    let rows = scrollable(body.width(Length::Fixed(total_w)))
        .id(GRID_SCROLL)
        .on_scroll(Message::GridScrolled)
        .height(Fill)
        .width(Length::Fixed(total_w + 14.0));

    let grid = column![header.width(Length::Fixed(total_w)), rows].height(Fill);
    let title = row![
        icon(Icon::Table, 18.0, style::ACCENT),
        text(t.name.clone()).size(17),
        caption(format!("{} · {} rows × {} columns", t.id, t.nrows, t.ncols())),
        space::horizontal(),
    ]
    .spacing(10)
    .align_y(Alignment::Center);
    column![
        container(title).padding([10, 14]),
        scrollable(container(grid).padding(iced::Padding { left: 14.0, right: 4.0, top: 0.0, bottom: 4.0 }))
            .id(GRID_COLUMNS)
            .on_scroll(Message::GridScrolledX)
            .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::default()))
            .height(Fill),
    ]
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Culling columns must not move the ones left: whatever the scroll position, the
    /// widths of the columns built plus the two pads have to come to the same total.
    #[test]
    fn culled_columns_and_their_pads_add_up() {
        let widths = [92.0f32, 240.0, 120.0, 92.0, 160.0, 200.0, 92.0];
        let total: f32 = widths.iter().sum();
        for view_w in [120.0f32, 300.0, 700.0, 5000.0] {
            let mut x = -ROW_HEADER_W;
            while x < total + ROW_HEADER_W {
                let (first, last, before, after) = visible_columns(&widths, x, Some(view_w));
                let shown: f32 = widths[first..last].iter().sum();
                assert!(
                    (before + shown + after - total).abs() < 0.01,
                    "scroll {x}, view {view_w}: {before} + {shown} + {after} != {total}"
                );
                x += 37.0;
            }
        }
    }

    /// Before anything is scrolled the viewport is unknown, and then every column is
    /// built -- which is what the first frame, and every screenshot test, renders.
    #[test]
    fn an_unknown_viewport_culls_nothing() {
        let widths = [92.0f32, 240.0, 120.0];
        assert_eq!(visible_columns(&widths, 0.0, None), (0, 3, 0.0, 0.0));
        assert_eq!(visible_columns(&[], 0.0, Some(500.0)), (0, 0, 0.0, 0.0));
    }

    /// A column just off each edge is still built, so dragging the scrollbar never shows
    /// a gap where one has not been drawn yet.
    #[test]
    fn the_columns_on_screen_are_the_ones_shown() {
        let widths = [100.0f32; 6];
        // Scrolled past the row header by two columns, a 250 px viewport covers 3 of them.
        let (first, last, before, _) = visible_columns(&widths, ROW_HEADER_W + 250.0, Some(250.0));
        assert_eq!((first, last), (2, 5));
        assert_eq!(before, 200.0);
    }
}
