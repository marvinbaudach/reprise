import { BEGINNER_ISSUES_URL, FEEDBACK_URL, TRANSLATE_URL } from '../../data/links';
import './sections.css';

export function ContributeSection() {
  return (
    <section id="contribute" className="section frame" aria-labelledby="contribute-heading">
      <h2 id="contribute-heading" className="section__title">
        Reprise is in beta. Help shape it.
      </h2>
      <ul className="link-rows">
        <li>
          <a href={FEEDBACK_URL}>Share test round feedback</a>
          <span>A GitHub discussion for what you find while testing</span>
        </li>
        <li>
          <a href={TRANSLATE_URL}>Translate Reprise</a>
          <span>One gettext catalog per language, no build needed</span>
        </li>
        <li>
          <a href={BEGINNER_ISSUES_URL}>Pick a beginner issue</a>
          <span>Open issues labelled good first issue</span>
        </li>
      </ul>
    </section>
  );
}
