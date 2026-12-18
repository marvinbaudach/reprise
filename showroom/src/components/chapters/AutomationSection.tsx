import { CLI_COMMANDS } from '../../data/headless';
import './AutomationSection.css';

export function AutomationSection() {
  return (
    <section
      id="automation"
      className="chapter-four"
      data-ground="oklch(13% 0.016 269)"
      aria-labelledby="automation-heading"
    >
      <div className="chapter-four__frame">
        <div className="chapter__split">
          <h2 id="automation-heading" className="chapter-four__title" data-reveal>
            The same library, ready for automation.
          </h2>
          <p className="chapter-four__intro" data-reveal>
            Scripts and AI agents reach it through one command-line tool.
          </p>
        </div>

        <details className="evidence-details">
          <summary>CLI commands</summary>
          <div className="headless-grid">
            <figure className="headless-card headless-card--terminal" data-reveal>
              <figcaption className="terminal-card__caption">
                <span className="terminal-card__dots" aria-hidden="true">
                  <span />
                  <span />
                  <span />
                </span>
                <span>reprise-cli</span>
              </figcaption>
              <div className="terminal-card__commands">
                {CLI_COMMANDS.map(({ command, nowrap }) => (
                  <p
                    className={nowrap ? 'terminal-card__command--nowrap' : undefined}
                    key={command}
                  >
                    <span aria-hidden="true">$</span> {`reprise-cli ${command}`}
                  </p>
                ))}
              </div>
              <p className="headless-card__note terminal-card__note">
                <code>--json</code> for machines, <code>--db</code> for a scratch library, and no
                playlist deletion without <code>--yes</code>.
              </p>
            </figure>
          </div>
        </details>
      </div>
    </section>
  );
}
