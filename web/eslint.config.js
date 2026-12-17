// ESLint config: code formatting only (no correctness rules).
// Run with `npm run lint`, or `npm run lint:fix` to fix what can be fixed automatically.
const globals = require('globals');
const stylistic = require('@stylistic/eslint-plugin');

module.exports = [
    {
        ignores: ['node_modules/**', 'public/css/**', 'public/js/**']
    },
    {
        files: ['*.js'],
        languageOptions: {
            sourceType: 'commonjs',
            globals: globals.node
        }
    },
    {
        files: ['public/**/*.js'],
        languageOptions: {
            sourceType: 'script',
            globals: globals.browser
        }
    },
    {
        files: ['**/*.js'],
        plugins: { '@stylistic': stylistic },
        rules: {
            // Every if/else/for/while body gets braces.
            'curly': ['error', 'all'],
            // `} else {` on one line. A block may stay on one line: `if (err) { console.log(err); }`
            '@stylistic/brace-style': ['error', '1tbs', { allowSingleLine: true }],
            // A one-line block holds a single statement: `if (x) { a(); }` passes, `if (x) { a(); b(); }` does not.
            '@stylistic/max-statements-per-line': ['error', { max: 2 }],

            '@stylistic/indent': ['error', 4, { SwitchCase: 1 }],
            '@stylistic/semi': ['error', 'always'],
            '@stylistic/quotes': ['error', 'single', { avoidEscape: true, allowTemplateLiterals: 'always' }],
            '@stylistic/comma-dangle': ['error', 'never'],
            '@stylistic/comma-spacing': 'error',
            '@stylistic/key-spacing': 'error',
            '@stylistic/keyword-spacing': 'error',
            '@stylistic/space-before-blocks': 'error',
            '@stylistic/space-infix-ops': 'error',
            '@stylistic/arrow-spacing': 'error',
            // Deprecated in favour of `list-style`, which would also force one item per line
            // in multi-line objects (e.g. `season, week,` grouped in res.render calls).
            '@stylistic/object-curly-spacing': ['error', 'always'],
            '@stylistic/array-bracket-spacing': ['error', 'never'],
            '@stylistic/space-in-parens': ['error', 'never'],
            '@stylistic/block-spacing': ['error', 'always'],
            '@stylistic/space-before-function-paren': ['error', { anonymous: 'always', named: 'never', asyncArrow: 'always' }],
            '@stylistic/no-trailing-spaces': 'error',
            '@stylistic/no-multiple-empty-lines': ['error', { max: 2, maxEOF: 0 }],
            '@stylistic/eol-last': ['error', 'always']
        }
    }
];
