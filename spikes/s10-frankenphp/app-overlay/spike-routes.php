
// ---- Spike S10 probe routes (throwaway) ----
Route::prefix('spike')->group(function () {
    Route::get('/info', fn () => response()->json([
        'php' => PHP_VERSION,
        'sapi' => PHP_SAPI,
        'uid' => function_exists('posix_getuid') ? posix_getuid() : null,
        'laravel' => app()->version(),
        'opcache' => function_exists('opcache_get_status') && ((opcache_get_status(false) ?: [])['opcache_enabled'] ?? false),
        'url' => url('/'),
        'secure' => request()->secure(),
        'client_ip' => request()->ip(),
        'upload_max' => ini_get('upload_max_filesize'),
        'post_max' => ini_get('post_max_size'),
    ]));
    Route::get('/db', fn () => [
        'ok' => \Illuminate\Support\Facades\DB::select('select 1 as x')[0]->x == 1,
        'driver' => \Illuminate\Support\Facades\DB::getDriverName(),
        'migrations' => \Illuminate\Support\Facades\DB::table('migrations')->count(),
    ]);
    Route::get('/cache', function () {
        \Illuminate\Support\Facades\Cache::put('spike', 'v', 60);
        return ['ok' => \Illuminate\Support\Facades\Cache::get('spike') === 'v', 'store' => config('cache.default')];
    });
    Route::get('/session', function (\Illuminate\Http\Request $r) {
        $n = $r->session()->get('n', 0) + 1;
        $r->session()->put('n', $n);
        return ['n' => $n, 'driver' => config('session.driver')];
    });
    Route::get('/queue', function () {
        $id = bin2hex(random_bytes(4));
        \App\Jobs\SpikeJob::dispatch($id);
        return ['id' => $id, 'connection' => config('queue.default')];
    });
    Route::get('/queue/{id}', fn (string $id) => ['done' => \Illuminate\Support\Facades\Cache::get("job:$id") === 'done']);
    Route::get('/schedule', fn () => ['ran' => \Illuminate\Support\Facades\Cache::get('schedule:ran')]);
    Route::post('/upload', function (\Illuminate\Http\Request $r) {
        $f = $r->file('f');
        if (! $f) {
            return response()->json(['error' => 'no file (limits?)', 'content_length' => $r->header('content-length')], 422);
        }
        $p = $f->store('spike');
        return ['size' => $f->getSize(), 'sha256' => hash_file('sha256', \Illuminate\Support\Facades\Storage::path($p))];
    })->withoutMiddleware([
        // Laravel 11-12 name, and the Laravel 13 replacement (origin-aware CSRF protection)
        'Illuminate\Foundation\Http\Middleware\ValidateCsrfToken',
        'Illuminate\Foundation\Http\Middleware\PreventRequestForgery',
    ]);
});
