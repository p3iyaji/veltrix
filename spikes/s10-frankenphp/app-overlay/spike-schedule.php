
// ---- Spike S10 schedule probe ----
\Illuminate\Support\Facades\Schedule::call(fn () => \Illuminate\Support\Facades\Cache::put('schedule:ran', now()->toIso8601String(), 600))->everyMinute();
