// SPDX-FileCopyrightText: 2026 Desk contributors
// SPDX-License-Identifier: MPL-2.0

//! Charts of Pages '09 written for the test, in the form that the documents
//! of the project have (B-365).

use desk_iwork::charts::Chart;
use desk_iwork::drawables::DrawableKind;
use desk_iwork::pages::parse_pages;
use desk_iwork::sf::{StrokePattern, Value};

/// The kind of the one object of a page of an index with styles.
fn object(styles: &str, object: &str) -> DrawableKind {
    let index = format!(
        r#"<?xml version="1.0"?><sl:document xmlns:sl="http://developer.apple.com/namespaces/sl" xmlns:sf="http://developer.apple.com/namespaces/sf" xmlns:sfa="http://developer.apple.com/namespaces/sfa">{styles}<sl:drawables><sl:page-group sl:page="1">{object}</sl:page-group></sl:drawables></sl:document>"#
    );
    let mut document = parse_pages(&index).unwrap();
    assert_eq!(document.drawables.len(), 1);
    document.drawables.remove(0).kind
}

fn chart(styles: &str, element: &str) -> Chart {
    match object(styles, element) {
        DrawableKind::Chart(chart) => *chart,
        other => panic!("{other:?}"),
    }
}

/// A chart of a type with a model.
fn info(kind: &str, model: &str) -> String {
    format!(
        r#"<sf:chart-info sf:chart-type="{kind}"><sf:style><sf:chart-style-ref sfa:IDREF="c"/></sf:style>{model}</sf:chart-info>"#
    )
}

/// The styles of a chart, with the lists of properties of its own style and of
/// that of its first series.
fn styles(own: &str, series: &str) -> String {
    format!(
        r#"<sl:stylesheet><sf:styles>
<sf:chart-series-style sf:ident="first" sfa:ID="s0"><sf:property-map>{series}</sf:property-map></sf:chart-series-style>
<sf:chart-style sf:ident="base"><sf:property-map><sf:Series_0><sf:chart-series-style-ref sfa:IDREF="s0"/></sf:Series_0></sf:property-map></sf:chart-style>
<sf:chart-style sf:parent-ident="base" sfa:ID="c"><sf:property-map>{own}</sf:property-map></sf:chart-style>
</sf:styles></sl:stylesheet>"#
    )
}

#[test]
fn b_365_the_table_of_a_chart_keeps_its_gaps() {
    let model = r#"<sf:chart-model sf:chart-direction="1">
<sf:chart-data>
<sf:mutable-array><sfa:number sfa:number="1.5" sfa:type="d"/><sfa:null/></sf:mutable-array>
<sf:mutable-array><sfa:number sfa:number="NaN" sfa:type="d"/></sf:mutable-array>
</sf:chart-data>
<sf:chart-column_names><sf:string sfa:string="A"/></sf:chart-column_names>
<sf:chart-row_names><sf:string sfa:string="one"/><sf:string sfa:string="two"/><sf:string sfa:string="three"/></sf:chart-row_names>
</sf:chart-model>"#;
    let chart = chart(&styles("", ""), &info("2", model));
    assert_eq!(chart.kind, 2);
    assert!(chart.series_in_columns);
    assert_eq!(chart.columns, ["A", ""]);
    assert_eq!(chart.rows, ["one", "two", "three"]);
    assert_eq!(chart.numbers, [vec![Some(1.5), None], vec![None]]);
}

#[test]
fn b_365_a_series_has_its_settings_and_the_look_of_its_style() {
    let model = r#"<sf:chart-model sf:chart-direction="0">
<sf:chart-data><sf:mutable-array><sfa:number sfa:number="1" sfa:type="i"/></sf:mutable-array></sf:chart-data>
<sf:model-property-bag><sfa:pair><sfa:key sfa:string="SFCChartModelSeriesStorageKey"/><sfa:value sfa:class="mutable-array">
<sfa:mutable-dictionary><sfa:pair><sfa:key sfa:string="SFCTrendLineTypeProperty"/><sfa:value sfa:number="1" sfa:type="i"/></sfa:pair></sfa:mutable-dictionary>
</sfa:value></sfa:pair></sf:model-property-bag>
</sf:chart-model>"#;
    let opacity = r#"<sf:SFC2DOpacityProperty><sf:number sfa:number="0.5" sfa:type="f"/></sf:SFC2DOpacityProperty>"#;
    let chart = chart(&styles("", opacity), &info("2", model));
    assert_eq!((chart.series.len(), chart.looks.len()), (1, 1));
    let settings = &chart.series[0].settings;
    assert_eq!(settings.number("SFCTrendLineTypeProperty"), Some(1.0));
    let look = &chart.looks[chart.series[0].look];
    assert_eq!(look.style.number("SFC2DOpacityProperty"), Some(0.5));
}

#[test]
fn b_365_a_part_whose_text_says_no_size_has_none() {
    let text = |part: &str, size: &str| {
        format!(
            "<sf:SFC{part}ParagraphStyleProperty><sf:paragraphstyle sfa:ID=\"{part}\"><sf:property-map><sf:fontSize>{size}</sf:fontSize></sf:property-map></sf:paragraphstyle></sf:SFC{part}ParagraphStyleProperty>"
        )
    };
    let own =
        text("Legend", "") + &text("ValueAxis", r#"<sf:number sfa:number="14" sfa:type="f"/>"#);
    let model = r#"<sf:chart-model><sf:chart-data><sf:mutable-array><sfa:number sfa:number="1" sfa:type="i"/></sf:mutable-array></sf:chart-data></sf:chart-model>"#;
    let chart = chart(&styles(&own, ""), &info("2", model));
    let size = |part: &str| {
        let name = format!("SFC{part}ParagraphStyleProperty");
        let (_, look) = chart.texts.iter().find(|(own, _)| *own == name).unwrap();
        look.number("fontSize")
    };
    assert_eq!((size("Legend"), size("ValueAxis")), (None, Some(14.0)));
}

#[test]
fn b_365_a_chart_without_a_table_is_named_as_left_out() {
    let empty = "<sf:chart-model><sf:chart-data/></sf:chart-model>";
    // A table of a million and a half numbers, most of them not in the file.
    let wide = format!(
        r#"<sf:chart-model><sf:chart-data><sf:mutable-array/></sf:chart-data><sf:chart-column_names>{names}</sf:chart-column_names><sf:chart-row_names>{names}</sf:chart-row_names></sf:chart-model>"#,
        names = r#"<sf:string sfa:string=""/>"#.repeat(1300)
    );
    for model in ["", empty, &wide] {
        let kind = object(&styles("", ""), &info("2", model));
        assert!(matches!(&kind, DrawableKind::Other(name) if name == "chart-info"));
    }
}

/// B-123 AC-28: the Warnings window lists a chart in 3D.
#[test]
fn b_365_a_chart_of_a_type_not_known_is_named_as_left_out() {
    let model = r#"<sf:chart-model><sf:chart-data><sf:mutable-array><sfa:number sfa:number="1" sfa:type="i"/></sf:mutable-array></sf:chart-data></sf:chart-model>"#;
    for kind in ["0", "6", "14", "22", "4000000000"] {
        let kind = object(&styles("", ""), &info(kind, model));
        assert!(matches!(&kind, DrawableKind::Other(name) if name == "chart-info"));
    }
}

#[test]
fn b_365_a_line_takes_its_dashes_from_the_line_that_has_them() {
    // The lines of a document share their patterns: only the first has it,
    // and the second opened as a solid line.
    let line = |pattern: &str| {
        format!(r#"<sf:stroke sf:width="2"><sf:color sfa:w="0" sfa:a="1"/>{pattern}</sf:stroke>"#)
    };
    let first = line(
        r#"<sf:pattern sf:phase="0" sf:type="pattern" sfa:ID="p"><sf:pattern><sf:element sf:val="3"/><sf:element sf:val="2"/></sf:pattern></sf:pattern>"#,
    );
    let second = line(r#"<sf:pattern-ref sfa:IDREF="p"/>"#);
    let own = format!(
        "<sf:first>{first}</sf:first><sf:second>{second}</sf:second><sf:none><sf:shadow sf:is-null=\"true\"/></sf:none>"
    );
    let index = format!(
        r#"<sl:document xmlns:sl="http://developer.apple.com/namespaces/sl" xmlns:sf="http://developer.apple.com/namespaces/sf" xmlns:sfa="http://developer.apple.com/namespaces/sfa"><sl:drawables><sl:page-group sl:page="1"><sf:drawable-shape><sf:style><sf:graphic-style><sf:property-map>{own}</sf:property-map></sf:graphic-style></sf:style></sf:drawable-shape></sl:page-group></sl:drawables></sl:document>"#
    );
    let document = parse_pages(&index).unwrap();
    let style = &document.drawables[0].style;
    let stroke = |name: &str| match style.get(name) {
        Some(Value::Stroke(stroke)) => stroke.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(stroke("first"), stroke("second"));
    let dashes = StrokePattern::Dashes(vec![3.0, 2.0]);
    assert_eq!(stroke("second").pattern, dashes);
    assert_eq!(style.get("none"), Some(&Value::Null));
}
