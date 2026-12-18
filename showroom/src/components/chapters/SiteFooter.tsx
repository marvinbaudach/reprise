import './SiteFooter.css';

const MARK = `${import.meta.env.BASE_URL}brand/reprise-mark.svg`;
// A static page under public/, so it is linked by its base-prefixed folder URL.
const PRIVACY = `${import.meta.env.BASE_URL}privacy/`;

export function SiteFooter() {
  return (
    <footer className="site-footer" data-ground="oklch(10.5% 0.012 269)">
      <div className="site-footer__frame">
        <div className="colophon">
          <img src={MARK} alt="" width={24} height={24} />
          <a className="colophon__source" href="https://github.com/marvinbaudach/reprise">
            github.com/
            <wbr />
            marvinbaudach/
            <wbr />
            reprise ↗
          </a>
          <p>GPL-3.0-or-later · beta</p>
          <a className="colophon__privacy" href={PRIVACY}>
            Privacy policy
          </a>
        </div>
      </div>
    </footer>
  );
}
