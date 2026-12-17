#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Tests of corpus/inventory/shared.py: the state of a row of a survey,
the function a row belongs to, and the mark of an item with code.

Usage: corpus/inventory/test_shared.py
"""
import collections
import unittest

import shared


def survey_row(verdict, evidence='screen', scope='In'):
    return {'scope': scope, 'verdict': verdict, 'evidence': evidence}


def item(status='Done', review='-'):
    return {'status': status, 'review': review}


def function(mark, why='Why.'):
    return {'mark': mark, 'why': why}


def cited(*states):
    """Rows of a survey that cite an item, one in each state given."""
    rows = [('key', state, 'B-001', f'PS-{n:04}', 'Item') for n, state in enumerate(states)]
    return collections.Counter(states), rows


class State(unittest.TestCase):
    def test_a_row_out_of_scope_is_out_whatever_its_verdict(self):
        self.assertEqual(shared.state(survey_row('absent', scope='Out')), 'out')
        self.assertEqual(shared.state(survey_row('same', scope='NA')), 'out')

    def test_a_row_that_differs_or_is_absent_is_a_gap(self):
        self.assertEqual(shared.state(survey_row('differs')), 'gap')
        self.assertEqual(shared.state(survey_row('absent', 'none')), 'gap')

    def test_a_row_seen_by_presence_alone_waits_for_a_check(self):
        self.assertEqual(shared.state(survey_row('same', 'presence')), 'check')
        self.assertEqual(shared.state(survey_row('unchecked')), 'check')

    def test_a_row_seen_to_work_is_ok(self):
        for verdict in ('same', 'moved', 'by decision'):
            self.assertEqual(shared.state(survey_row(verdict, 'test')), 'ok')

    def test_a_planned_row_is_planned(self):
        self.assertEqual(shared.state(survey_row('planned', 'rule')), 'planned')


class FunctionOf(unittest.TestCase):
    def test_the_first_rule_that_matches_wins(self):
        row = {'where': 'Menu state with a chart selected', 'item': 'Format > Chart'}
        self.assertEqual(shared.function_of('pages', row), 'shell.menu-state')

    def test_a_rule_of_one_survey_leaves_the_others_alone(self):
        row = {'where': 'Insert', 'item': 'Page Number'}
        self.assertEqual(shared.function_of('pages', row), 'writer.structure')
        self.assertEqual(shared.function_of('numbers', row), 'tables.sheets')

    def test_a_row_no_rule_matches_has_no_function(self):
        self.assertIsNone(shared.function_of('pages', {'where': 'Nowhere', 'item': 'Nothing'}))


class MarkOf(unittest.TestCase):
    def mark(self, an_item, a_function, *states):
        counts, rows = cited(*states)
        return shared.mark_of(an_item, a_function, counts, rows)[0]

    def test_a_function_to_refactor_wins_over_the_rows_of_the_item(self):
        self.assertEqual(self.mark(item(), function('refactor'), 'ok', 'ok'), 'refactor')

    def test_one_gap_asks_for_an_adjustment(self):
        self.assertEqual(self.mark(item(), function('adjust'), 'ok', 'gap', 'check'), 'adjust')

    def test_a_row_not_run_asks_for_a_review(self):
        self.assertEqual(self.mark(item(), function('adjust'), 'ok', 'check'), 'review')

    def test_an_item_no_row_cites_asks_for_a_review(self):
        self.assertEqual(self.mark(item(), function('reusable')), 'review')
        self.assertEqual(self.mark(item(), function('reusable'), 'planned'), 'review')

    def test_a_second_look_of_the_inventory_asks_for_a_review(self):
        self.assertEqual(self.mark(item(review='the target changed'), function('adjust'), 'ok'), 'review')

    def test_every_row_seen_to_work_is_reusable(self):
        self.assertEqual(self.mark(item(), function('adjust'), 'ok', 'ok'), 'reusable')

    def test_an_item_started_takes_the_mark_of_its_function(self):
        started = item('Started')
        self.assertEqual(self.mark(started, function('adjust'), 'planned'), 'adjust')
        self.assertEqual(self.mark(started, function('missing'), 'planned'), 'adjust')
        self.assertEqual(self.mark(started, function('reusable'), 'planned'), 'reusable')
        self.assertEqual(self.mark(started, function('review'), 'planned'), 'review')
        self.assertEqual(self.mark(started, function('-'), 'planned'), 'review')

    def test_the_reason_names_three_rows_and_counts_the_rest(self):
        counts, rows = cited('gap', 'gap', 'gap', 'gap', 'gap')
        why = shared.mark_of(item(), function('adjust'), counts, rows)[1]
        self.assertIn('PS-0000 Item; PS-0001 Item; PS-0002 Item; and 2 more', why)


if __name__ == '__main__':
    unittest.main()
