"""Write a baseline comparison for a reader."""
from baseline_compare import grouped
from baseline_normalise import DERIVED, RULES

SHOWN = 12
GRAPHS_SHOWN = 3


def code(text):
    """Text of a built site as inline code, whatever it contains."""
    text = ' '.join(str(text).split()) or '(nothing)'
    fence = '`' * (max((len(run) for run in _runs(text)), default=0) + 1)
    pad = ' ' if '`' in text else ''
    return f'{fence}{pad}{text}{pad}{fence}'


def _runs(text):
    return [run for run in ''.join(c if c == '`' else ' ' for c in text).split() if run]


def listed(title, items, lines, show=code):
    if not items:
        return
    lines += ['', f'**{title}: {len(items)}**', '']
    lines += [f'- {show(item)}' for item in list(items)[:SHOWN]]
    if len(items) > SHOWN:
        lines.append(f'- and {len(items) - SHOWN} more, in the JSON report')


def mebibytes(size):
    return f'{size / 2**20:.0f} MiB'


def exits(build):
    return ', '.join(str(code) for code in build.exits)


def summary(results):
    lines = ['| Repository | Result | Exit codes | Files | Time | Peak memory |',
             '| --- | --- | --- | --- | --- | --- |']
    for result in results:
        old, new = result.builds
        files = result.comparison.files
        lines.append(
            f'| {result.name} | {result.verdict()} | {exits(old)} → {exits(new)} '
            f'| {files[0]} → {files[1]} | {old.seconds:.1f} s → {new.seconds:.1f} s '
            f'| {mebibytes(old.peak_bytes)} → {mebibytes(new.peak_bytes)} |')
    return lines


def link(pair):
    return f'{code(pair[0])} to {code(pair[1])}'


def differences(comparison):
    lines = []
    listed('Outputs added', comparison.added, lines)
    listed('Outputs removed', comparison.removed, lines)
    links = comparison.links
    listed('Page routes added', links['routes_added'], lines)
    listed('Page routes removed', links['routes_removed'], lines)
    listed('Links that stopped working (page, target)', links['links_stopped'], lines, link)
    listed('Links to something that neither side has (page, target)',
           links['links_introduced_broken'], lines, link)
    listed('Links that work now (page, target)', links['links_repaired'], lines, link)
    listed('Pages that lost anchors', links['anchors_removed'].items(), lines,
           lambda item: f'{code(item[0])}: {len(item[1])}, such as {code(item[1][0])}')
    if comparison.changed:
        lines += ['', f'**Outputs changed: {len(comparison.changed)}**, grouped by their first '
                  'change', '']
        groups = grouped(comparison.changed)
        for (old, new), names in groups[:SHOWN]:
            lines += [f'- {len(names)} file(s), such as {code(names[0])}',
                      f'  - before: {code(old)}', f'  - after: {code(new)}']
        if len(groups) > SHOWN:
            lines.append(f'- and {len(groups) - SHOWN} more groups, in the JSON report')
    for name, predicates in list(comparison.graphs.items())[:GRAPHS_SHOWN]:
        lines += ['', f'Statements of {code(name)} by predicate:', '',
                  '| Predicate | Removed | Added |', '| --- | --- | --- |']
        ordered = sorted(predicates.items(),
                         key=lambda item: -(item[1]['removed'] + item[1]['added']))
        lines += [f'| {code(predicate)} | {counts["removed"]} | {counts["added"]} |'
                  for predicate, counts in ordered[:SHOWN]]
        if len(ordered) > SHOWN:
            lines += ['', f'And {len(ordered) - SHOWN} more predicates, in the JSON report.']
    if len(comparison.graphs) > GRAPHS_SHOWN:
        lines += ['', f'And {len(comparison.graphs) - GRAPHS_SHOWN} more graphs, in the JSON '
                  'report.']
    listed('PDFs that differ, with the same text', comparison.layout, lines)
    listed('PDFs that differ and were not read, because pdftotext is missing or failed',
           comparison.unread, lines)
    listed('Outputs that differ only in identifiers computed from content', comparison.derived,
           lines)
    return lines


def issue_lines(kinds):
    changed = {kind: counts for kind, counts in kinds.items()
               if counts['added'] or counts['removed']}
    if not changed:
        return []
    lines = ['', '| Quality issues | Before | After | Removed | Added |',
             '| --- | --- | --- | --- | --- |']
    lines += [f'| {kind} | {counts["before"]} | {counts["after"]} '
              f'| {sum(counts["removed"].values())} | {sum(counts["added"].values())} |'
              for kind, counts in changed.items()]
    for kind, counts in changed.items():
        for side in ('removed', 'added'):
            listed(f'{kind}, {side}', counts[side], lines)
    return lines


def phases(builds):
    names = list(dict.fromkeys([*builds[0].phases, *builds[1].phases]))
    if not names:
        return []

    def seconds(build, name):
        return f'{build.phases[name]:.2f} s' if name in build.phases else 'not reported'
    lines = ['', '<details><summary>Stage times</summary>', '',
             '| Stage | Before | After |', '| --- | --- | --- |']
    lines += [f'| {name} | {seconds(builds[0], name)} | {seconds(builds[1], name)} |'
              for name in names]
    return [*lines, '', '</details>']


def section(result):
    lines = ['', f'## {result.name}', '', result.verdict().capitalize() + '.']
    if any(build.exits[-1] != 0 for build in result.builds):
        lines += ['', f'Exit codes: before {exits(result.builds[0])}, '
                  f'after {exits(result.builds[1])}. The output of each command is beside the '
                  'built files.']
    lines += differences(result.comparison) + issue_lines(result.issues)
    broken = result.comparison.links['links_broken_on_both']
    if broken:
        lines += ['', f'{broken} link(s) are broken on both sides.']
    if result.comparison.normalised:
        lines += ['', 'Normalised: ' + ', '.join(
            f'{rule} in {count} file(s)'
            for rule, count in sorted(result.comparison.normalised.items())) + '.']
    return lines + phases(result.builds)


def markdown(versions, results):
    lines = ['# GraphArch baseline', '']
    lines += [f'- {side}: {code(version)}' for side, version in zip(('before', 'after'), versions)]
    lines += ['', *summary(results), '',
              'Not counted as a difference:', '']
    lines += [f'- {name}: {text}' for name, text in RULES.items()]
    lines += ['', f'Counted, but listed separately: {DERIVED}.', '',
              'The memory is the peak of the largest process of a build, not the sum of its '
              'processes. Stages overlap: "plan" contains the stages before it, and "reason" is '
              'part of others.']
    for result in results:
        lines += section(result)
    return '\n'.join(lines) + '\n'
