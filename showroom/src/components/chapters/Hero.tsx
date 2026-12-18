import { FILM_DURATION_LABEL } from '../../data/film';
import { HeroProduct } from '../showcase/HeroProduct';
import './chapters.css';

export function Hero() {
  return (
    <section
      id="rp-top"
      className="hero"
      aria-labelledby="hero-heading"
      data-ground="oklch(13% 0.014 269)"
      data-showcase="design-hero"
    >
      <div className="hero__grid">
        <div className="hero__copy">
          <h1 id="hero-heading" className="hero__headline">
            A music player for GNOME and Android.
          </h1>
          <p className="hero__lead">
            Your library on the desktop and in your pocket, written in Rust, native on both, synced
            between them.
          </p>
          <div className="hero__actions">
            <a className="action action--primary" href="#film">
              <span aria-hidden="true">▶</span> Watch the film{' '}
              <span className="action__duration">{FILM_DURATION_LABEL}</span>
            </a>
            <a className="action action--text" href="#install">
              Install <span aria-hidden="true">↓</span>
            </a>
          </div>
        </div>
        <HeroProduct />
      </div>
      <div className="hero__byline frame">
        <span>Free software · GPL-3.0-or-later · Beta</span>
      </div>
    </section>
  );
}
