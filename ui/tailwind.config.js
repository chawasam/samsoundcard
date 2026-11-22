export default {
  content: ['./index.html', './src/**/*.{js,jsx}'],
  darkMode: 'class',
  theme: {
    // Font sizes scale with --ts (Settings > Text size) without changing the layout.
    fontSize: {
      xs: ['calc(0.75rem * var(--ts))', { lineHeight: '1.35' }],
      sm: ['calc(0.875rem * var(--ts))', { lineHeight: '1.4' }],
      base: ['calc(1rem * var(--ts))', { lineHeight: '1.5' }],
      lg: ['calc(1.125rem * var(--ts))', { lineHeight: '1.5' }],
      xl: ['calc(1.25rem * var(--ts))', { lineHeight: '1.4' }],
      '2xl': ['calc(1.5rem * var(--ts))', { lineHeight: '1.3' }],
      '3xl': ['calc(1.875rem * var(--ts))', { lineHeight: '1.25' }],
    },
    extend: {
      colors: {
        white: 'rgb(var(--white) / <alpha-value>)',
        zinc: {
          50: 'rgb(var(--gray-50) / <alpha-value>)',
          100: 'rgb(var(--gray-100) / <alpha-value>)',
          200: 'rgb(var(--gray-200) / <alpha-value>)',
          300: 'rgb(var(--gray-300) / <alpha-value>)',
          400: 'rgb(var(--gray-400) / <alpha-value>)',
          500: 'rgb(var(--gray-500) / <alpha-value>)',
          600: 'rgb(var(--gray-600) / <alpha-value>)',
          700: 'rgb(var(--gray-700) / <alpha-value>)',
          800: 'rgb(var(--gray-800) / <alpha-value>)',
          900: 'rgb(var(--gray-900) / <alpha-value>)',
          950: 'rgb(var(--gray-950) / <alpha-value>)',
        },
        violet: {
          50: 'rgb(var(--accent-50) / <alpha-value>)',
          100: 'rgb(var(--accent-100) / <alpha-value>)',
          200: 'rgb(var(--accent-200) / <alpha-value>)',
          300: 'rgb(var(--accent-300) / <alpha-value>)',
          400: 'rgb(var(--accent-400) / <alpha-value>)',
          500: 'rgb(var(--accent-500) / <alpha-value>)',
          600: 'rgb(var(--accent-600) / <alpha-value>)',
          700: 'rgb(var(--accent-700) / <alpha-value>)',
          800: 'rgb(var(--accent-800) / <alpha-value>)',
          900: 'rgb(var(--accent-900) / <alpha-value>)',
          950: 'rgb(var(--accent-950) / <alpha-value>)',
        },
      },
    },
  },
  plugins: [],
}
