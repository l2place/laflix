import { Link } from 'react-router-dom';
import { Logo } from '@/components/brand/Logo';

export default function NotFoundPage() {
  return (
    <div className="container-page flex min-h-[70vh] flex-col items-center justify-center pt-24 text-center">
      <Logo variant="mark" markClassName="h-14 w-14" />
      <p className="eyebrow mt-6">Error 404</p>
      <h1 className="mt-2 font-display text-4xl font-extrabold tracking-tight text-white">This scene was cut.</h1>
      <p className="mt-3 max-w-md text-copy-secondary">The page you're looking for isn't in the reel. Head back to the homepage and keep browsing.</p>
      <Link to="/" className="mt-7 inline-flex h-11 items-center rounded-md bg-white px-6 text-sm font-semibold text-ink transition hover:bg-white/85">Back to Home</Link>
    </div>
  );
}
