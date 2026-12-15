const path = require('path');
const sqlite3 = require('sqlite3').verbose();

const dburl = process.env.DATABASE_URL || 'sqlite:local/local.db';
const dbfile = path.resolve(__dirname, '..', dburl.replace(/^sqlite:/, ''));

// Match the bot's sqlx default so a pooler's write waits for the bot instead of failing with SQLITE_BUSY
const BUSY_TIMEOUT_MS = 5000;

// Opens one connection per request (routes run their own BEGIN/COMMIT on it, so it must not be shared)
// and closes it once the response is done. If the DB cannot be opened, the error page is sent instead.
const LoadDB = (res, callback) => {
    let db = new sqlite3.Database(dbfile, (err) => {
        if (err) {
            console.log('Cannot open sqlite DB, error: ', err.message);
            res.status(500).render('error.html');
            return;
        }

        db.configure('busyTimeout', BUSY_TIMEOUT_MS);
        // 'close' fires once the response is sent or the client went away; queued statements still run first
        res.once('close', () => db.close((err) => {
            if (err) {
                console.log('Cannot close sqlite DB, error: ', err.message);
            }
        }));
        callback(db);
    });
};

module.exports = LoadDB;
