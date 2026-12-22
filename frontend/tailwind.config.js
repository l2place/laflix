/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{ts,tsx}'],
  theme: {
    extend: {
      colors: {
        ink: {
          DEFAULT: '#080808',
          soft: '#111111',
          card: '#181818',
          raised: '#222222',
          line: '#292929',
        },
        brand: {
          DEFAULT: '#E50914',
          hover: '#F6121D',
          deep: '#B0060F',
        },
        copy: {
          DEFAULT: '#FFFFFF',
          secondary: '#A1A1AA',
          muted: '#71717A',
        },
        success: '#3DD68C',
        warning: '#F5A524',
      },
      fontFamily: {
        sans: ['"Inter Variable"', 'Inter', 'system-ui', 'sans-serif'],
        display: ['"Archivo Variable"', 'Archivo', 'Inter', 'system-ui', 'sans-serif'],
      },
      boxShadow: {
        card: '0 18px 40px -18px rgba(0,0,0,0.85)',
        lift: '0 24px 60px -20px rgba(0,0,0,0.9)',
        glow: '0 0 0 3px rgba(229,9,20,0.55), 0 12px 40px -10px rgba(229,9,20,0.45)',
      },
      transitionTimingFunction: {
        cinema: 'cubic-bezier(0.22, 1, 0.36, 1)',
      },
      letterSpacing: {
        wordmark: '0.08em',
      },
      keyframes: {
        shimmer: {
          '0%': { backgroundPosition: '-600px 0' },
          '100%': { backgroundPosition: '600px 0' },
        },
        'fade-up': {
          '0%': { opacity: '0', transform: 'translateY(14px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
        'slow-zoom': {
          '0%': { transform: 'scale(1.04)' },
          '100%': { transform: 'scale(1.12)' },
        },
      },
      animation: {
        shimmer: 'shimmer 1.8s linear infinite',
        'fade-up': 'fade-up 0.55s cubic-bezier(0.22, 1, 0.36, 1) both',
        'slow-zoom': 'slow-zoom 18s ease-out both',
      },
    },
  },
  plugins: [],
};
