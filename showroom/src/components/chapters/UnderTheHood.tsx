import { GATES } from 'virtual:merge-gates';
import { MEASUREMENTS, permalink, REPOSITORY, RULEBOOK, TESTING } from '../../data/links';
import './sections.css';

export function UnderTheHood() {
  return (
    <section id="under-the-hood" className="section frame" aria-labelledby="under-the-hood-heading">
      <h2 id="under-the-hood-heading" className="section__title">
        Under the hood
      </h2>
      <ul className="facts">
        <li>
          One Rust core runs the GNOME app, the Android app, a command-line tool and an MCP server.
        </li>
        <li>Every change passes {GATES.length} automated checks before it merges.</li>
        <li>
          Reprise is built with AI assistance. The source, the tests and the UX rulebook are public.
        </li>
      </ul>
      <div className="inline-links">
        <a href={REPOSITORY}>Source</a>
        <a href={permalink(RULEBOOK)}>Rulebook</a>
        <a href={permalink(TESTING)}>How it is tested</a>
        <a href={permalink(MEASUREMENTS)}>Measurements</a>
      </div>
    </section>
  );
}
