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
        line: '#2a2a2a',
      },
      fontFamily: {
        display: ['"Archivo Black"', 'Impact', 'sans-serif'],
        sans: ['Inter', 'system-ui', 'sans-serif'],
      },
      boxShadow: {
        card: '0 24px 70px rgba(0,0,0,0.55)',
        shot: '0 40px 120px rgba(0,0,0,0.75), 0 0 80px rgba(229,9,20,0.12)',
        red: '0 10px 32px rgba(229,9,20,0.35)',
      },
      keyframes: {
        fadeUp: { from: { opacity: '0', transform: 'translateY(16px)' }, to: { opacity: '1', transform: 'none' } },
        float: { '0%,100%': { transform: 'translateY(0)' }, '50%': { transform: 'translateY(-8px)' } },
        glow: { '0%,100%': { opacity: '0.55' }, '50%': { opacity: '0.9' } },
        slideDown: { from: { opacity: '0', transform: 'translateY(-8px)' }, to: { opacity: '1', transform: 'none' } },
      },
      animation: {
        fadeUp: 'fadeUp .6s cubic-bezier(.2,.8,.2,1) both',
        float: 'float 6s ease-in-out infinite',
        glow: 'glow 7s ease-in-out infinite',
        slideDown: 'slideDown .18s ease-out both',
      },
    },
  },
  plugins: [],
};