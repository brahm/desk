# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""The controls of each tab of the Inspector, read from Desk Writer, Desk Tables
and Desk Slides as built on 17 December 2026 through the accessibility tree,
so that a mockup of a pane leaves out nothing the app has. Each tab is a list
of groups; a group is a title and its rows; a row is a label, its controls as
tuples that start with the kind and the name, and the loose texts it shows. A group
marked header is shown by the head of the pane, one marked paged belongs to a
document with pages alone, and one marked styles starts with a gallery of
styles, which the tree does not list. plan.py draws them."""

PANES = {
    'text.style': [
        ('Paragraph Style', 'header', [
            ('', [('menu', 'Paragraph Style', 'Body')], []),
        ]),
        ('Font', '', [
            ('Family', [('button', 'Font Family', 'Liberation Serif')], []),
            ('Type', [('combo', 'Type', 'Regular')], []),
            ('Size', [('spin', 'Size', 'pt', 11, 0)], []),
            ('Style', [('toggle', 'Bold', 'format-text-bold', False), ('toggle', 'Italic', 'format-text-italic', False), ('toggle', 'Underline', 'format-text-underline', False), ('toggle', 'Strikethrough', 'format-text-strikethrough', False)], []),
            ('Fill', [('combo', 'Fill', 'Color Fill')], []),
            ('Text Color', [('icon', 'Text Color', 'color', False)], []),
            ('Saved Fills', [('icon', 'Saved Fills', 'view-grid', False)], []),
            ('Advanced Options', [('button', 'Advanced Options', 'Advanced Options')], []),
            ('Character Style', [('menu', 'Character Style', 'None')], []),
        ]),
        ('Alignment', '', [
            ('Horizontal', [('toggle', 'Align Left', 'format-justify-left', True), ('toggle', 'Center', 'format-justify-center', False), ('toggle', 'Align Right', 'format-justify-right', False), ('toggle', 'Justify', 'format-justify-fill', False), ('toggle', 'Right to Left', 'format-text-direction-rtl', False)], []),
        ]),
        ('Spacing', '', [
            ('Line Spacing', [('spin', 'Line Spacing', 'Lines', 1.2, 1)], []),
            ('Before Paragraph', [('spin', 'Before Paragraph', 'pt', 0, 0)], []),
            ('After Paragraph', [('spin', 'After Paragraph', 'pt', 6, 0)], []),
        ]),
        ('Bullets & Numbering', '', [
            ('List', [('combo', 'List', 'None')], []),
        ]),
        ('Characters', '', [
            ('Outline', [('switch', 'Outline', False)], []),
            ('Language', [('combo', 'Language', 'Portuguese (Brazil)')], []),
            ('Emphasis Marks', [('combo', 'Emphasis Marks', 'None')], []),
        ]),
        ('Text Shadow', '', [
            ('Text Shadow', [('icon', 'Text Shadow: Color', 'color', False), ('switch', 'Text Shadow', False)], []),
            ('Shadow Angle', [('spin', 'Shadow Angle', '°', 315, 0)], []),
            ('Shadow Offset', [('spin', 'Shadow Offset', 'pt', 4, 0)], []),
            ('Shadow Blur', [('spin', 'Shadow Blur', 'pt', 4, 0)], []),
            ('Shadow Opacity', [('spin', 'Shadow Opacity', '%', 75, 0)], []),
        ]),
        ('Drop Cap', '', [
            ('', [('icon', 'Drop Cap Styles', 'view-grid', False)], []),
            ('Drop Cap', [('switch', 'Drop Cap', False)], []),
            ('Lines', [('spin', 'Lines', '', 3, 0)], []),
            ('Characters', [('spin', 'Characters', '', 1, 0)], []),
            ('Raised Lines', [('spin', 'Raised Lines', 'Above the first line of the text', 0, 0)], []),
            ('Follow the Shape', [('switch', 'Follow the Shape', False)], []),
            ('Outdent', [('spin', 'Outdent', '%', 0, 0)], []),
            ('Spacing', [('spin', 'Spacing', 'pt', 0, 0)], []),
            ('Background Shape', [('icon', 'Background Shape: Color', 'color', False), ('switch', 'Background Shape', False)], []),
            ('Letter Size', [('spin', 'Letter Size', '%', 80, 0)], []),
            ('Corner Radius', [('spin', 'Corner Radius', '%', 20, 0)], []),
            ('Border', [('icon', 'Border: Color', 'color', False), ('switch', 'Border', False)], []),
            ('Border Width', [('spin', 'Border Width', 'pt', 1, 0)], []),
            ('Border Style', [('combo', 'Border Style', 'Solid')], []),
        ]),
    ],
    'text.layout': [
        ('Paragraph Style', 'header', [
            ('', [('menu', 'Paragraph Style', 'Body')], []),
        ]),
        ('Indents', '', [
            ('First Line', [('spin', 'First Line', 'cm', 0, 1)], []),
            ('Left', [('spin', 'Left', 'cm', 0, 1)], []),
            ('Right', [('spin', 'Right', 'cm', 0, 1)], []),
        ]),
        ('Tab Stops', '', [
            ('', [('icon', 'Add Tab Stop', 'list-add', False)], []),
            ('Default Tabs', [('spin', 'Default Tabs', 'cm', 1.3, 1)], []),
        ]),
        ('Layout', '', [
            ('Columns', [('spin', 'Columns', '', 1, 0)], []),
            ('Gap Between Columns', [('spin', 'Gap Between Columns', 'cm', 0, 1)], []),
            ('Equal Column Width', [('switch', 'Equal Column Width', True)], []),
            ('Before Layout', [('spin', 'Before Layout', 'cm', 0, 1)], []),
            ('After Layout', [('spin', 'After Layout', 'cm', 0, 1)], []),
            ('Left Margin', [('spin', 'Left Margin', 'cm', 0, 1)], []),
            ('Right Margin', [('spin', 'Right Margin', 'cm', 0, 1)], []),
        ]),
        ('Background and Borders', '', [
            ('Paragraph Background', [('icon', 'Paragraph Background: Color', 'color', False), ('switch', 'Paragraph Background', False)], []),
            ('Borders and Rules', [('combo', 'Borders and Rules', 'None')], []),
            ('Line Style', [('combo', 'Line Style', 'Solid')], []),
            ('Line Width', [('spin', 'Line Width', 'pt', 0, 0)], []),
            ('Line Color', [('icon', 'Line Color: Color', 'color', False)], []),
            ('Offset', [('spin', 'Offset', 'pt', 0, 0)], []),
        ]),
    ],
    'text.more': [
        ('Paragraph Style', 'header', [
            ('', [('menu', 'Paragraph Style', 'Body')], []),
        ]),
        ('Link', '', [
            ('Link', [('icon', 'Link', 'insert-link', False)], ['A web page, an email or a bookmark']),
        ]),
        ('Hyphenation', '', [
            ('Hyphenate Words', [('switch', 'Hyphenate Words', False)], []),
        ]),
    ],
    'shape.style': [
        ('Object Styles', '', [
            ('', [('icon', 'Style Commands', 'view-more', False), ('toggle', 'Basic', '', True), ('toggle', 'Blue', '', False), ('toggle', 'Green', '', False), ('toggle', 'Orange', '', False), ('toggle', 'Red Outline', '', False), ('toggle', 'Gray', '', False)], ['Basic (default)']),
        ]),
        ('Graphic', '', [
            ('Fill', [('combo', 'Fill', 'Color Fill')], []),
            ('Fill Color', [('icon', 'Fill Color', 'color', False)], []),
            ('Saved Fills', [('icon', 'Saved Fills', 'view-grid', False)], []),
            ('Stroke', [('combo', 'Stroke', 'Solid')], []),
            ('Stroke Color', [('icon', 'Stroke Color', 'color', False)], []),
            ('Stroke Width', [('spin', 'Stroke Width', 'pt', 1, 0)], []),
            ('Shadow', [('switch', 'Shadow', False)], []),
            ('Reflection', [('switch', 'Reflection', False)], []),
            ('Opacity', [('spin', 'Opacity', '%', 100, 0)], []),
            ('Title', [('switch', 'Title', False)], []),
            ('Caption', [('switch', 'Caption', False)], []),
        ]),
        ('Shape', '', [
            ('Star Points', [('spin', 'Star Points', '', 5, 0)], []),
            ('Inner Radius', [('spin', 'Inner Radius', '%', 38, 0)], []),
        ]),
    ],
    'shape.text': [
        ('Font', '', [
            ('Family', [('button', 'Font Family', 'Inter')], []),
            ('Type', [('combo', 'Type', 'Regular')], []),
            ('Size', [('spin', 'Size', 'pt', 11, 0)], []),
            ('Style', [('toggle', 'Bold', 'format-text-bold', False), ('toggle', 'Italic', 'format-text-italic', False), ('toggle', 'Underline', 'format-text-underline', False), ('toggle', 'Strikethrough', 'format-text-strikethrough', False)], []),
            ('Fill', [('combo', 'Fill', 'Color Fill')], []),
            ('Text Color', [('icon', 'Text Color', 'color', False)], []),
            ('Saved Fills', [('icon', 'Saved Fills', 'view-grid', False)], []),
        ]),
        ('Alignment', '', [
            ('Horizontal', [('toggle', 'Align Left', 'format-justify-left', False), ('toggle', 'Center', 'format-justify-center', True), ('toggle', 'Align Right', 'format-justify-right', False), ('toggle', 'Justify', 'format-justify-fill', False), ('toggle', 'Right to Left', 'format-text-direction-rtl', False)], []),
            ('List', [('combo', 'List', 'None')], []),
        ]),
        ('Spacing', '', [
            ('Line Spacing', [('spin', 'Line Spacing', 'Lines', 1.2, 1)], []),
            ('Before Paragraph', [('spin', 'Before Paragraph', 'pt', 0, 0)], []),
            ('After Paragraph', [('spin', 'After Paragraph', 'pt', 6, 0)], []),
        ]),
        ('Text Box', '', [
            ('Inside Margin', [('spin', 'Inside Margin', 'cm', 0, 1)], []),
            ('Vertical Alignment', [('combo', 'Vertical Alignment', 'Middle')], []),
            ('Columns', [('spin', 'Columns', '', 1, 0)], []),
        ]),
    ],
    'shape.arrange': [
        ('Arrange', '', [
            ('Order', [('icon', 'Bring to Front', 'desk-front', False), ('icon', 'Send to Back', 'desk-back', False)], []),
            ('Align, Distribute and Flip', [('icon', 'Arrange', 'view-more', False)], []),
        ]),
        ('Metrics', '', [
            ('X', [('spin', 'X', 'cm', 8.5, 1)], []),
            ('Y', [('spin', 'Y', 'cm', 12.0, 1)], []),
            ('Width', [('spin', 'Width', 'cm', 6.0, 1)], []),
            ('Height', [('spin', 'Height', 'cm', 6.0, 1)], []),
            ('Constrain Proportions', [('switch', 'Constrain Proportions', False)], []),
            ('Rotate', [('spin', 'Rotate', '°', 0, 0)], []),
            ('Flip', [('icon', 'Flip Horizontally', 'object-flip-horizontal', False), ('icon', 'Flip Vertically', 'object-flip-vertical', False)], []),
        ]),
        ('Wrap', 'paged', [
            ('Inline with Text', [('switch', 'Inline with Text', False)], []),
            ('Wrap', [('combo', 'Wrap', 'Both Sides')], []),
            ('Tight', [('switch', 'Tight', False)], []),
            ('Extra Space', [('spin', 'Extra Space', 'cm', 0, 1)], []),
            ('Locked', [('switch', 'Locked', False)], []),
        ]),
        ('Link', '', [
            ('Link', [('icon', 'Link', 'insert-link', False)], ['Where a click on the object goes']),
        ]),
        ('Placeholder', '', [
            ('Placeholder', [('combo', 'Placeholder', 'None')], []),
            ('Tag', [('entry', 'Tag', '')], []),
        ]),
    ],
    'line.style': [
        ('Object Styles', '', [
            ('', [('icon', 'Style Commands', 'view-more', False), ('toggle', 'Basic', '', True), ('toggle', 'Thick', '', False), ('toggle', 'Dashed', '', False), ('toggle', 'Dotted', '', False), ('toggle', 'Blue', '', False), ('toggle', 'Red', '', False)], ['Basic (default)']),
        ]),
        ('Graphic', '', [
            ('Stroke', [('combo', 'Stroke', 'Solid')], []),
            ('Stroke Color', [('icon', 'Stroke Color', 'color', False)], []),
            ('Stroke Width', [('spin', 'Stroke Width', 'pt', 1, 0)], []),
            ('Start of the Line', [('combo', 'Start of the Line', 'None')], []),
            ('End of the Line', [('combo', 'End of the Line', 'None')], []),
            ('Shadow', [('switch', 'Shadow', False)], []),
            ('Reflection', [('switch', 'Reflection', False)], []),
            ('Opacity', [('spin', 'Opacity', '%', 100, 0)], []),
            ('Title', [('switch', 'Title', False)], []),
            ('Caption', [('switch', 'Caption', False)], []),
        ]),
    ],
    'textbox.style': [
        ('Paragraph Style', 'header', [
            ('', [('menu', 'Paragraph Style', 'Standard')], []),
        ]),
        ('Font', '', [
            ('Family', [('button', 'Font Family', 'Inter')], []),
            ('Type', [('combo', 'Type', 'Regular')], []),
            ('Size', [('spin', 'Size', 'pt', 11, 0)], []),
            ('Style', [('toggle', 'Bold', 'format-text-bold', False), ('toggle', 'Italic', 'format-text-italic', False), ('toggle', 'Underline', 'format-text-underline', False), ('toggle', 'Strikethrough', 'format-text-strikethrough', False)], []),
            ('Fill', [('combo', 'Fill', 'Color Fill')], []),
            ('Text Color', [('icon', 'Text Color', 'color', False)], []),
            ('Saved Fills', [('icon', 'Saved Fills', 'view-grid', False)], []),
            ('Advanced Options', [('button', 'Advanced Options', 'Advanced Options')], []),
            ('Character Style', [('menu', 'Character Style', 'None')], []),
        ]),
        ('Alignment', '', [
            ('Horizontal', [('toggle', 'Align Left', 'format-justify-left', True), ('toggle', 'Center', 'format-justify-center', False), ('toggle', 'Align Right', 'format-justify-right', False), ('toggle', 'Justify', 'format-justify-fill', False), ('toggle', 'Right to Left', 'format-text-direction-rtl', False)], []),
        ]),
        ('Spacing', '', [
            ('Line Spacing', [('spin', 'Line Spacing', 'Lines', 1.2, 1)], []),
            ('Before Paragraph', [('spin', 'Before Paragraph', 'pt', 0, 0)], []),
            ('After Paragraph', [('spin', 'After Paragraph', 'pt', 6, 0)], []),
        ]),
        ('Bullets & Numbering', '', [
            ('List', [('combo', 'List', 'None')], []),
        ]),
        ('Characters', '', [
            ('Outline', [('switch', 'Outline', False)], []),
            ('Language', [('combo', 'Language', 'Portuguese (Brazil)')], []),
            ('Emphasis Marks', [('combo', 'Emphasis Marks', 'None')], []),
        ]),
        ('Text Shadow', '', [
            ('Text Shadow', [('icon', 'Text Shadow: Color', 'color', False), ('switch', 'Text Shadow', False)], []),
            ('Shadow Angle', [('spin', 'Shadow Angle', '°', 315, 0)], []),
            ('Shadow Offset', [('spin', 'Shadow Offset', 'pt', 4, 0)], []),
            ('Shadow Blur', [('spin', 'Shadow Blur', 'pt', 4, 0)], []),
            ('Shadow Opacity', [('spin', 'Shadow Opacity', '%', 75, 0)], []),
        ]),
        ('Drop Cap', '', [
            ('', [('icon', 'Drop Cap Styles', 'view-grid', False)], []),
            ('Drop Cap', [('switch', 'Drop Cap', False)], []),
            ('Lines', [('spin', 'Lines', '', 3, 0)], []),
            ('Characters', [('spin', 'Characters', '', 1, 0)], []),
            ('Raised Lines', [('spin', 'Raised Lines', 'Above the first line of the text', 0, 0)], []),
            ('Follow the Shape', [('switch', 'Follow the Shape', False)], []),
            ('Outdent', [('spin', 'Outdent', '%', 0, 0)], []),
            ('Spacing', [('spin', 'Spacing', 'pt', 0, 0)], []),
            ('Background Shape', [('icon', 'Background Shape: Color', 'color', False), ('switch', 'Background Shape', False)], []),
            ('Letter Size', [('spin', 'Letter Size', '%', 80, 0)], []),
            ('Corner Radius', [('spin', 'Corner Radius', '%', 20, 0)], []),
            ('Border', [('icon', 'Border: Color', 'color', False), ('switch', 'Border', False)], []),
            ('Border Width', [('spin', 'Border Width', 'pt', 1, 0)], []),
            ('Border Style', [('combo', 'Border Style', 'Solid')], []),
        ]),
    ],
    'image.style': [
        ('Object Styles', '', [
            ('', [('icon', 'Style Commands', 'view-more', False), ('toggle', 'Single', '', False), ('toggle', 'Thin Border', '', False), ('toggle', 'Shadow', '', False), ('toggle', 'Reflection', '', False), ('toggle', 'Photo', '', False), ('toggle', 'Gallery', '', False)], ['No style']),
        ]),
        ('Graphic', '', [
            ('Fill', [('combo', 'Fill', 'None')], []),
            ('Saved Fills', [('icon', 'Saved Fills', 'view-grid', False)], []),
            ('Stroke', [('combo', 'Stroke', 'None')], []),
            ('Shadow', [('switch', 'Shadow', False)], []),
            ('Reflection', [('switch', 'Reflection', False)], []),
            ('Opacity', [('spin', 'Opacity', '%', 100, 0)], []),
            ('Title', [('switch', 'Title', False)], []),
            ('Caption', [('switch', 'Caption', False)], []),
        ]),
    ],
    'image.image': [
        ('Image', '', [
            ('', [('button', 'Restore Colors', 'Restore Colors'), ('scale', 'Exposure', ''), ('scale', 'Saturation', ''), ('button', 'Enhance', 'Enhance'), ('button', 'Adjust Image…', 'Adjust Image…'), ('button', 'Reduce File Size', 'Reduce File Size'), ('button', 'Reset Image', 'Reset Image')], []),
            ('File', [('button', 'Replace…', 'Replace…')], ['Another file, in the same place']),
            ('Mask', [('switch', 'Mask', False)], []),
            ('Instant Alpha', [('toggle', 'Take Out a Color', 'color-select', False)], ['Take Out a Color', 'Click a color in the picture, and drag to take out more or less']),
            ('Exposure', [('spin', 'Exposure', '', 0, 0)], []),
            ('Saturation', [('spin', 'Saturation', '', 0, 0)], []),
            ('Description', [('entry', 'Description', '')], []),
        ]),
    ],
    'image.arrange': [
        ('Arrange', '', [
            ('Order', [('icon', 'Bring to Front', 'desk-front', False), ('icon', 'Send to Back', 'desk-back', False)], []),
            ('Align, Distribute and Flip', [('icon', 'Arrange', 'view-more', False)], []),
        ]),
        ('Metrics', '', [
            ('X', [('spin', 'X', 'cm', 8.5, 1)], []),
            ('Y', [('spin', 'Y', 'cm', 12.0, 1)], []),
            ('Width', [('spin', 'Width', 'cm', 6.0, 1)], []),
            ('Height', [('spin', 'Height', 'cm', 6.0, 1)], []),
            ('Constrain Proportions', [('switch', 'Constrain Proportions', False)], []),
            ('Original Size', [], ['The size the picture was made at']),
            ('Rotate', [('spin', 'Rotate', '°', 0, 0)], []),
            ('Flip', [('icon', 'Flip Horizontally', 'object-flip-horizontal', False), ('icon', 'Flip Vertically', 'object-flip-vertical', False)], []),
        ]),
        ('Wrap', 'paged', [
            ('Inline with Text', [('switch', 'Inline with Text', False)], []),
            ('Wrap', [('combo', 'Wrap', 'Both Sides')], []),
            ('Tight', [('switch', 'Tight', False)], []),
            ('Alpha', [('spin', 'Alpha', '', 0, 0)], ['How opaque the picture must be for the text to go around it, in percent']),
            ('Extra Space', [('spin', 'Extra Space', 'cm', 0, 1)], []),
            ('Locked', [('switch', 'Locked', False)], []),
        ]),
        ('Link', '', [
            ('Link', [('icon', 'Link', 'insert-link', False)], ['Where a click on the object goes']),
        ]),
        ('Placeholder', '', [
            ('Placeholder', [('combo', 'Placeholder', 'None')], []),
            ('Tag', [('entry', 'Tag', '')], []),
        ]),
    ],
    'table.table': [
        ('Table Styles', 'styles', [
            ('', [('button', 'Copy Style', 'Copy Style'), ('button', 'Paste Style', 'Paste Style'), ('button', 'Create Style', 'Create Style')], []),
        ]),
        ('Table', '', [
            ('Name', [('entry', 'Name', '')], []),
            ('Title', [('switch', 'Title', False)], []),
            ('Outline Table Title', [('switch', 'Outline Table Title', False)], []),
            ('Header Rows', [('spin', 'Header Rows', '', 1, 0)], []),
            ('Header Columns', [('spin', 'Header Columns', '', 1, 0)], []),
            ('Footer Rows', [('spin', 'Footer Rows', '', 0, 0)], []),
            ('Repeat Header Rows on Each Page', [('switch', 'Repeat Header Rows on Each Page', True)], []),
            ('Alternating Row Color', [('switch', 'Alternating Row Color', False)], []),
            ('Table Font Size', [('spin', 'Table Font Size', 'pt', 10, 0)], []),
            ('Return Moves to Next Cell', [('switch', 'Return Moves to Next Cell', True)], []),
            ('Suggest Values of the Column', [('switch', 'Suggest Values of the Column', True)], []),
            ('Right to Left', [('switch', 'Right to Left', False)], []),
            ('Tab in the Last Cell', [('combo', 'Tab in the Last Cell', 'Adds a Row')], []),
        ]),
        ('Rows and Columns', '', [
            ('', [('button', 'Merge', 'Merge'), ('button', 'Sort', 'Sort'), ('button', 'Fill', 'Fill')], []),
            ('Rows', [('spin', 'Rows', '', 8, 0)], []),
            ('Columns', [('spin', 'Columns', '', 1, 0)], []),
        ]),
    ],
    'table.cell': [
        ('Cell', '', [
            ('Data Format', [('combo', 'Data Format', 'Automatic')], []),
            ('Decimals', [('spin', 'Decimals', '', 2, 0)], []),
            ('Thousands Separator', [('switch', 'Thousands Separator', False)], []),
            ('Fill', [('switch', 'Fill', False)], []),
            ('Wrap Text in Cell', [('switch', 'Wrap Text in Cell', True)], []),
            ('Borders', [('combo', 'Borders', 'No Borders')], []),
            ('Border Width', [('spin', 'Border Width', 'pt', 1, 0)], []),
            ('Comment', [('entry', 'Comment', '')], []),
        ]),
        ('Conditional Highlighting', '', [
            ('Highlight When', [('combo', 'Highlight When', 'None')], []),
            ('Value', [('entry', 'Value', '')], []),
        ]),
    ],
    'table.text': [
        ('Cell Text', '', [
            ('Font', [('toggle', 'Bold', 'format-text-bold', False), ('toggle', 'Italic', 'format-text-italic', False), ('toggle', 'Underline', 'format-text-underline', False), ('toggle', 'Strikethrough', 'format-text-strikethrough', False)], []),
            ('Size', [('spin', 'Size', 'Points; 0 for that of the table', 11, 0)], []),
            ('Alignment', [('combo', 'Alignment', 'Automatic')], []),
            ('Vertical Alignment', [('combo', 'Vertical Alignment', 'Top')], []),
        ]),
    ],
    'table.arrange': [
        ('Arrange', '', [
            ('Order', [('icon', 'Bring to Front', 'desk-front', False), ('icon', 'Send to Back', 'desk-back', False)], []),
            ('Align, Distribute and Flip', [('icon', 'Arrange', 'view-more', False)], []),
        ]),
        ('Metrics', '', [
            ('X', [('spin', 'X', 'cm', 8.5, 1)], []),
            ('Y', [('spin', 'Y', 'cm', 12.0, 1)], []),
            ('Width', [('spin', 'Width', 'cm', 6.0, 1)], []),
            ('Height', [('spin', 'Height', 'cm', 6.0, 1)], []),
            ('Constrain Proportions', [('switch', 'Constrain Proportions', False)], []),
            ('Rotate', [('spin', 'Rotate', '°', 0, 0)], []),
            ('Flip', [('icon', 'Flip Horizontally', 'object-flip-horizontal', False), ('icon', 'Flip Vertically', 'object-flip-vertical', False)], []),
        ]),
        ('Wrap', 'paged', [
            ('Inline with Text', [('switch', 'Inline with Text', False)], []),
            ('Wrap', [('combo', 'Wrap', 'Above and Below')], []),
            ('Extra Space', [('spin', 'Extra Space', 'cm', 0, 1)], []),
            ('Locked', [('switch', 'Locked', False)], []),
        ]),
        ('Link', '', [
            ('Link', [('icon', 'Link', 'insert-link', False)], ['Where a click on the object goes']),
        ]),
        ('Placeholder', '', [
            ('Placeholder', [('combo', 'Placeholder', 'None')], []),
            ('Tag', [('entry', 'Tag', '')], []),
        ]),
    ],
    'chart.chart': [
        ('Chart Styles', 'styles', [
            ('', [('button', 'Copy Style', 'Copy Style'), ('button', 'Paste Style', 'Paste Style'), ('button', 'Create Style', 'Create Style')], []),
        ]),
        ('Chart', '', [
            ('Chart Type', [('combo', 'Chart Type', 'Column')], []),
            ('Chart Data', [('button', 'Chart Data', 'Edit Data')], []),
            ('Title', [('switch', 'Title', False)], []),
            ('Title Text', [('entry', 'Title Text', '')], []),
            ('Legend', [('switch', 'Legend', True)], []),
            ('Chart Colors', [('combo', 'Chart Colors', 'Default')], []),
            ('Gap Between Bars', [('spin', 'Gap Between Bars', '%', 40, 0)], []),
            ('Rounded Corners', [('spin', 'Rounded Corners', '%', 0, 0)], []),
            ('3D', [('switch', '3D', False)], []),
        ]),
        ('Chart Font', '', [
            ('Text Of', [('combo', 'Text Of', 'Whole Chart')], []),
            ('Font', [('toggle', 'Bold', 'format-text-bold', False), ('toggle', 'Italic', 'format-text-italic', False)], ['None']),
            ('Size', [('spin', 'Size', 'pt', 11, 0)], []),
        ]),
        ('Interactive Chart', '', [
            ('Interactive Chart', [('switch', 'Interactive Chart', False)], []),
        ]),
    ],
    'chart.axis': [
        ('Value Axis', '', [
            ('Axis Title', [('entry', 'Axis Title', '')], []),
            ('Axis Line', [('switch', 'Axis Line', False)], []),
            ('Fixed Minimum', [('switch', 'Fixed Minimum', False)], []),
            ('Fixed Maximum', [('switch', 'Fixed Maximum', False)], []),
            ('Minimum', [('spin', 'Minimum', '', 0, 0)], []),
            ('Maximum', [('spin', 'Maximum', '', 0, 0)], []),
            ('Steps', [('spin', 'Steps', '0 for automatic', 0, 0)], []),
            ('Scale', [('combo', 'Scale', 'Linear')], []),
            ('Value Labels', [('switch', 'Value Labels', True)], []),
            ('Label Angle', [('spin', 'Label Angle', '°', 0, 0)], []),
            ('Decimals', [('spin', 'Decimals', '-1 for automatic', 2, 0)], []),
            ('Prefix', [('entry', 'Prefix', '')], []),
            ('Suffix', [('entry', 'Suffix', '')], []),
            ('Show Minimum Value', [('switch', 'Show Minimum Value', True)], []),
            ('Gridlines', [('switch', 'Gridlines', True)], []),
            ('Minor Gridlines', [('switch', 'Minor Gridlines', False)], []),
            ('Minor Steps', [('spin', 'Minor Steps', '', 0, 0)], []),
            ('Tick Marks', [('switch', 'Tick Marks', False)], []),
        ]),
        ('Reference Lines', '', [
            ('', [('button', 'Add Reference Line', 'Add Reference Line')], []),
        ]),
        ('Category Axis', '', [
            ('Axis Title', [('entry', 'Axis Title', '')], []),
            ('Axis Line', [('switch', 'Axis Line', True)], []),
            ('Category Labels', [('switch', 'Category Labels', True)], []),
            ('Label Angle', [('spin', 'Label Angle', '°', 0, 0)], []),
            ('Gridlines', [('switch', 'Gridlines', False)], []),
            ('Tick Marks', [('switch', 'Tick Marks', True)], []),
        ]),
    ],
    'chart.series': [
        ('Series', '', [
            ('Series', [('combo', 'Series', 'Region 1')], []),
            ('Value Labels', [('switch', 'Value Labels', False)], []),
            ('Label Position', [('combo', 'Label Position', 'Outside')], []),
            ('Trendline', [('combo', 'Trendline', 'None')], []),
            ('Error Bars', [('combo', 'Error Bars', 'None')], []),
        ]),
    ],
    'chart.arrange': [
        ('Arrange', '', [
            ('Order', [('icon', 'Bring to Front', 'desk-front', False), ('icon', 'Send to Back', 'desk-back', False)], []),
            ('Align, Distribute and Flip', [('icon', 'Arrange', 'view-more', False)], []),
        ]),
        ('Metrics', '', [
            ('X', [('spin', 'X', 'cm', 8.5, 1)], []),
            ('Y', [('spin', 'Y', 'cm', 12.0, 1)], []),
            ('Width', [('spin', 'Width', 'cm', 6.0, 1)], []),
            ('Height', [('spin', 'Height', 'cm', 6.0, 1)], []),
            ('Constrain Proportions', [('switch', 'Constrain Proportions', False)], []),
            ('Rotate', [('spin', 'Rotate', '°', 0, 0)], []),
            ('Flip', [('icon', 'Flip Horizontally', 'object-flip-horizontal', False), ('icon', 'Flip Vertically', 'object-flip-vertical', False)], []),
        ]),
        ('Wrap', 'paged', [
            ('Inline with Text', [('switch', 'Inline with Text', False)], []),
            ('Wrap', [('combo', 'Wrap', 'Above and Below')], []),
            ('Extra Space', [('spin', 'Extra Space', 'cm', 0, 1)], []),
            ('Locked', [('switch', 'Locked', False)], []),
        ]),
        ('Link', '', [
            ('Link', [('icon', 'Link', 'insert-link', False)], ['Where a click on the object goes']),
        ]),
        ('Placeholder', '', [
            ('Placeholder', [('combo', 'Placeholder', 'None')], []),
            ('Tag', [('entry', 'Tag', '')], []),
        ]),
    ],
    'document.doc': [
        ('Page', '', [
            ('Top Margin', [('spin', 'Top Margin', 'cm', 0, 1)], []),
            ('Bottom Margin', [('spin', 'Bottom Margin', 'cm', 0, 1)], []),
            ('Left Page Margin', [('spin', 'Left Page Margin', 'cm', 0, 1)], []),
            ('Right Page Margin', [('spin', 'Right Page Margin', 'cm', 0, 1)], []),
            ('Paper', [('combo', 'Paper', 'A4')], []),
            ('Landscape', [('switch', 'Landscape', False)], []),
            ('Vertical Text', [('switch', 'Vertical Text', False)], []),
        ]),
        ('Document', '', [
            ('Document Body', [('switch', 'Document Body', True)], []),
            ('Hyphenate the Document', [('switch', 'Hyphenate the Document', True)], []),
            ('Use Ligatures', [('switch', 'Use Ligatures', True)], []),
            ('Facing Pages', [('switch', 'Facing Pages', False)], []),
        ]),
        ('Headers and Footers', '', [
            ('Headers', [('switch', 'Headers', False)], []),
            ('Header Margin', [('spin', 'Header Margin', 'cm', 0, 1)], []),
            ('Footers', [('switch', 'Footers', False)], []),
            ('Footer Margin', [('spin', 'Footer Margin', 'cm', 0, 1)], []),
            ('Header', [('entry', 'Header', '')], []),
            ('Footer', [('entry', 'Footer', '')], []),
        ]),
        ('Footnotes and Endnotes', '', [
            ('Notes', [('combo', 'Notes', 'Footnotes')], []),
            ('Format', [('combo', 'Format', '1, 2, 3')], []),
            ('Numbering', [('combo', 'Numbering', 'Solid')], []),
            ('Space Between Notes', [('spin', 'Space Between Notes', 'cm', 0, 1)], []),
        ]),
        ('Table of Contents', '', [
            ('', [('button', 'Update Now', 'Update Now')], []),
            ('Styles to Include', [('button', 'Styles to Include', 'Styles to Include')], ['Headings, once a table is inserted']),
            ('Make Page Numbers Links', [('switch', 'Make Page Numbers Links', True)], []),
        ]),
        ('Mail Merge', '', [
            ('', [('button', 'Merge', 'Merge')], []),
            ('Populate With', [('menu', 'Choose', 'Choose')], []),
            ('Add Merge Field', [('menu', 'Add', 'Add')], []),
            ('Match Fields', [('button', 'Match…', 'Match…')], []),
            ('Preview', [('switch', 'Preview', False)], []),
        ]),
    ],
    'document.section': [
        ('Section', '', [
            ('New Section', [('button', 'Create', 'Create')], ['A section break at the cursor']),
            ('Fill', [('combo', 'Fill', 'No Fill')], []),
            ('Saved Fills', [('icon', 'Saved Fills', 'view-grid', False)], []),
            ('Section Starts On', [('combo', 'Section Starts On', 'Any Page')], []),
            ('Continue Page Numbers', [('switch', 'Continue Page Numbers', True)], []),
            ('Start Page Numbers At', [('spin', 'Start Page Numbers At', '', 0, 0)], []),
            ('Page Number Format', [('combo', 'Page Number Format', '1, 2, 3')], []),
            ('Hide on First Page', [('switch', 'Hide on First Page', False)], []),
            ('Different First Page', [('switch', 'Different First Page', False)], []),
            ('Different Left and Right Pages', [('switch', 'Different Left and Right Pages', False)], []),
        ]),
    ],
    'document.bookmarks': [
        ('Bookmarks', '', [
            ('', [('combo', 'By Page', 'By Page'), ('button', 'Add Bookmark', 'Add Bookmark')], ['Add Bookmark marks the selection, or the word at the cursor. An empty name takes a bookmark away.']),
        ]),
        ('Bookmark Suggestions', '', [
            ('Styles to Suggest', [('button', 'Styles to Suggest', 'Styles to Suggest')], ['None']),
        ]),
    ],
    'document.info': [
        ('Statistics', '', [
            ('', [('button', 'Show All', 'Show All')], []),
            ('Words', [], ['127']),
            ('Characters', [], ['680']),
            ('Paragraphs', [], ['9']),
            ('Sections', [], ['1']),
            ('Graphics', [], ['0']),
        ]),
    ],
}

# What the plan adds to a tab: the end of its key, the group, the row and the row of the
# backlog. A row with the label of one the app has takes its place.
ADDED = [
    ('.arrange', 'Arrange', ('Order', [('icon', 'Bring to Front', 'desk-front'), ('icon', 'Bring Forward', 'go-up'), ('icon', 'Send Backward', 'go-down'), ('icon', 'Send to Back', 'desk-back')], []), 'B-124'),
    ('.arrange', 'Arrange', ('Group', [('icon', 'Group', 'desk-group'), ('icon', 'Ungroup', 'desk-ungroup')], []), 'B-124'),
    ('.arrange', 'Arrange', ('Locked', [('switch', 'Locked', False)], []), 'B-182'),
    ('.arrange', 'Wrap', ('Placement', [('combo', 'Placement', 'Move with Text')], []), 'B-124'),
]
