import './chrome.css';

/** One link per section a visitor looks for, in page order. */
const SECTIONS: readonly { id: string; label: string }[] = [
  { id: 'features', label: 'Features' },
  { id: 'film', label: 'Film' },
  { id: 'install', label: 'Install' },
  { id: 'automation', label: 'Automation' },
];

const MARK = `${import.meta.env.BASE_URL}brand/reprise-mark.svg`;

/**
 * The header is transparent over the hero and only takes on a surface once the
 * page has moved — the choreography sets `data-lifted`. The wordmark is set in
 * Archivo rather than pulled from the brand lockup: the lockup's own wordmark is
 * Fraunces on `currentColor`, which as an `<img>` renders black on this ground.
 */
export function SiteHeader() {
  return (
    <header id="site-header" className="site-header" data-lifted="false">
      <a className="site-header__id" href="#rp-top">
        <img className="site-header__mark" src={MARK} alt="" width={24} height={24} />
        <span className="site-header__wordmark">Reprise</span>
        <span className="site-header__state">Beta</span>
      </a>

      <nav className="site-header__nav" aria-label="Sections">
        {SECTIONS.map((section) => (
          <a key={section.id} data-navlink data-current="false" href={`#${section.id}`}>
            {section.label}
          </a>
        ))}
        <a className="site-header__source" href="https://github.com/marvinbaudach/reprise">
          Source ↗
        </a>
      </nav>
    </header>
  );
}
