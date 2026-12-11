"""Build the theme conformance gallery with the supplied GraphArch engine."""
import argparse
import json
import shutil
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent
PDF_CONTROL_EXEMPT = frozenset({'EkgfSiteTheme'})
THEMES = (
    ('repository', 'RepositoryTheme'), ('reader', 'ReaderTheme'),
    ('specification', 'SpecificationTheme'), ('overview', 'OverviewTheme'),
    ('ekgf', 'EkgfTheme'), ('ekgf-documentation', 'EkgfDocumentationTheme'),
    ('ekgf-site', 'EkgfSiteTheme'),
    ('ekgf-project', 'EkgfProjectTheme'),
)


def definitions(slug, theme):
    return f'''@prefix ga: <https://ekgf.org/ontology/grapharch#> .
@prefix dct: <http://purl.org/dc/terms/> .
@prefix artgov: <https://ekgf.org/ontology/artifact-governance#> .
<urn:grapharch:theme-guide> a ga:Project ; dct:title "Theme specimen" ;
    ga:repository <https://github.com/example/theme-guide> ; ga:target <urn:theme:site> .
<urn:theme:scope> a ga:Scope .
<urn:theme:site> a ga:Target ; dct:title "Theme specimen" ;
    ga:scope <urn:theme:scope> ; ga:profile <urn:theme:profile> ;
    ga:renderer ga:WebsiteRenderer ; ga:destination "site" ;
    ga:publisher <urn:theme:publisher> ; ga:documentType ga:OverviewDocument ;
    ga:slug "{slug}" .
<urn:theme:profile> a ga:Profile ; ga:theme ga:{theme} ; ga:pairedPdf true .
<urn:theme:publisher> a artgov:Authority ; ga:slug "example" ;
    <http://www.w3.org/2000/01/rdf-schema#label> "Example publisher" .
'''


def build(output, engine, selected=None):
    if not engine:
        raise ValueError('Supply a GraphArch executable or verified engine command after --')
    output.mkdir(parents=True, exist_ok=False)
    report = []
    with tempfile.TemporaryDirectory(prefix='grapharch-theme-guide-') as temporary:
        # This is an independent publication, not the engine's repository site.
        # Keep byte-identical native inputs outside the engine checkout so its
        # repository discovery cannot add GraphArch's code, data or PDF identity.
        source = Path(temporary) / 'content'
        shutil.copytree(ROOT / 'content', source)
        for slug, theme in THEMES:
            if selected is not None and slug != selected:
                continue
            config = Path(temporary) / f'{slug}.ttl'
            config.write_text(definitions(slug, theme))
            destination = output / slug
            subprocess.run([*engine, 'publication', 'build-site',
                            '--source', str(source), '--definitions', str(config),
                            '--project', 'urn:grapharch:theme-guide', '--target', 'urn:theme:site',
                            '--edition', 'default', '--output-root', str(destination)], check=True)
            site = destination / 'site'
            pdf = 'example-theme-guide.pdf'
            if not (site / 'index.html').is_file() or not (site / 'guide/index.html').is_file():
                raise ValueError(f'{theme}: missing homepage or reading page')
            with (site / pdf).open('rb') as stream:
                if stream.read(5) != b'%PDF-':
                    raise ValueError(f'{theme}: missing valid PDF edition')
            # The EKGF site theme reproduces ekgf.org, whose header has no PDF control.
            if theme not in PDF_CONTROL_EXEMPT and pdf not in (site / 'index.html').read_text():
                raise ValueError(f'{theme}: website does not link to its PDF')
            if not (destination / 'documentation.nq').is_file():
                raise ValueError(f'{theme}: missing retained documentation graph')
            report.append({'theme': theme, 'preview': f'{slug}/site/index.html',
                           'reading': f'{slug}/site/guide/index.html',
                           'pdf': f'{slug}/site/{pdf}'})
    (output / 'report.json').write_text(json.dumps(report, indent=2) + '\n')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, required=True)
    parser.add_argument('--theme', choices=[slug for slug, _ in THEMES])
    parser.add_argument('engine', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    engine = args.engine[1:] if args.engine[:1] == ['--'] else args.engine
    build(args.output.resolve(), engine, args.theme)
