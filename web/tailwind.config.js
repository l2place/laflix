/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        ink: '#141414',
        surface: '#181818',
        'surface-3': '#2c2c2c',
        copy: '#e5e5e5',
        muted: '#b3b3b3',
        dim: '#929292',
        accent: '#e50914',
        'accent-hover': '#f6121d',
        'accent-deep': '#9e0810',
        green: '#46d369',
        'err': '#ff8a8a',
        line: '#2e2e2e',
        'line-2': '#3c3c3c',
      },
      fontFamily: {
        display: ['"Archivo Black"', 'Impact', 'sans-serif'],
        sans: ['Inter', 'system-ui', 'sans-serif'],
      },
      boxShadow: {
        card: '0 18px 50px rgba(0,0,0,0.55)',
        glow: '0 0 0 1px rgba(229,9,20,0.55), 0 0 24px rgba(229,9,20,0.28)',
      },
      keyframes: {
        fadeIn: { from: { opacity: '0' }, to: { opacity: '1' } },
        riseIn: { from: { opacity: '0', transform: 'translateY(14px) scale(0.985)' }, to: { opacity: '1', transform: 'none' } },
        slideDown: { from: { opacity: '0', transform: 'translateY(-8px)' }, to: { opacity: '1', transform: 'none' } },
        shimmer: { '0%': { backgroundPosition: '200% 0' }, '100%': { backgroundPosition: '-200% 0' } },
      },
      animation: {
        fadeIn: 'fadeIn .25s ease-out both',
        riseIn: 'riseIn .32s cubic-bezier(.2,.8,.2,1) both',
        slideDown: 'slideDown .18s ease-out both',
      },
    },
  },
  plugins: [],
};