package io.github.juanluci.starling;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.Intent;
import android.net.Uri;
import android.widget.Toast;
import java.io.*;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.Locale;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;
import org.json.JSONArray;
import org.json.JSONObject;

/** Only explicit user actions export a report. Directory scans and copies never run on the UI thread. */
final class BenchmarkFiles {
    static final int EXPORT = 4102;
    private final Activity host;
    String pending;

    BenchmarkFiles(Activity host) { this.host = host; }

    static File report(File home, String name) throws FileNotFoundException {
        if (name == null || !name.matches("benchmark_[A-Za-z0-9._-]{1,80}_[0-9]{8}-[0-9]{4}\\.zip"))
            throw new FileNotFoundException();
        try {
            File file = new File(home.getCanonicalFile(), "performance/benchmarks/" + name);
            if (file.isFile() && file.equals(file.getCanonicalFile())) return file;
        } catch (IOException ignored) {}
        throw new FileNotFoundException();
    }

    private boolean alive() { return !host.isFinishing() && !host.isDestroyed(); }
    private void message(int id) {
        host.runOnUiThread(() -> {
            if (alive()) Toast.makeText(host, id, Toast.LENGTH_LONG).show();
        });
    }

    static String summary(File file, boolean details) throws Exception {
        try (ZipFile zip = new ZipFile(file)) {
            ZipEntry entry = zip.getEntry("benchmark-summary.json");
            if (entry == null || entry.getSize() < 1 || entry.getSize() > 131072) throw new IOException();
            byte[] bytes = new byte[(int) entry.getSize()];
            try (DataInputStream input = new DataInputStream(zip.getInputStream(entry))) {
                input.readFully(bytes);
            }
            JSONObject doc = new JSONObject(new String(bytes, "UTF-8"));
            JSONObject stats = doc.getJSONObject("overall");
            String heat = stats.isNull("battery_max_c") ? "–" :
                    String.format(Locale.ROOT, "%.1f", stats.getDouble("battery_max_c"));
            StringBuilder result = new StringBuilder(String.format(Locale.ROOT,
                    "%.1f FPS • 1%% Low %.1f • Max %s °C",
                    stats.getDouble("avg_fps"), stats.getDouble("low_1pct_fps"), heat));
            if (details) {
                JSONArray stages = doc.getJSONArray("stages");
                for (int i = 0; i < Math.min(5, stages.length()); i++) {
                    JSONObject stage = stages.getJSONObject(i);
                    result.append(String.format(Locale.ROOT, "\n%d. %s: %.1f FPS • p99 %.1f ms",
                            i + 1, stage.getString("name"), stage.getDouble("avg_fps"),
                            stage.getDouble("p99_ms")));
                }
            }
            return result.toString();
        }
    }

    void show() {
        new Thread(() -> {
            File home = host.getFilesDir();
            File[] files = new File(home, "performance/benchmarks").listFiles();
            if (files == null) files = new File[0];
            Arrays.sort(files, Comparator.comparingLong(File::lastModified).reversed());
            ArrayList<String> names = new ArrayList<>(), labels = new ArrayList<>(), cards = new ArrayList<>();
            for (File file : files) {
                if (!alive()) return;
                String name = file.getName();
                try { file = report(home, name); } catch (IOException e) { continue; }
                String card;
                try { card = summary(file, true); }
                catch (Exception e) { card = host.getString(R.string.benchmark_unreadable); }
                names.add(name);
                labels.add(name + "\n" + card.split("\n", 2)[0]);
                cards.add(card);
            }
            host.runOnUiThread(() -> {
                if (!alive()) return;
                AlertDialog.Builder list = new AlertDialog.Builder(host)
                        .setTitle(R.string.benchmark_saved)
                        .setNegativeButton(android.R.string.cancel, null);
                if (labels.isEmpty()) list.setMessage(R.string.benchmark_empty);
                else list.setItems(labels.toArray(new String[0]), (d, i) -> card(names.get(i), cards.get(i)));
                list.show();
            });
        }, "Benchmark list").start();
    }

    private void card(String name, String detail) {
        new AlertDialog.Builder(host).setTitle(name)
                .setMessage(detail + "\n\n" + host.getString(R.string.benchmark_privacy))
                .setPositiveButton(R.string.benchmark_share, (d, i) -> share(name))
                .setNeutralButton(R.string.benchmark_save, (d, i) -> save(name))
                .setNegativeButton(R.string.benchmark_delete, (d, i) ->
                        new AlertDialog.Builder(host).setTitle(R.string.benchmark_confirm).setMessage(name)
                                .setNegativeButton(android.R.string.cancel, null)
                                .setPositiveButton(R.string.benchmark_delete, (x, y) -> {
                                    try {
                                        if (!report(host.getFilesDir(), name).delete()) throw new IOException();
                                    } catch (IOException e) { message(R.string.benchmark_error); }
                                    show();
                                }).show())
                .setOnCancelListener(d -> show()).show();
    }

    private void share(String name) {
        Uri uri = Uri.parse("content://" + host.getPackageName() + ".updates/benchmarks/" + Uri.encode(name));
        Intent send = new Intent(Intent.ACTION_SEND).setType("application/zip");
        send.putExtra(Intent.EXTRA_STREAM, uri).setClipData(ClipData.newRawUri("benchmark", uri));
        send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        try { host.startActivity(Intent.createChooser(send, null)); }
        catch (RuntimeException e) { message(R.string.benchmark_error); }
    }

    private void save(String name) {
        pending = name;
        Intent create = new Intent(Intent.ACTION_CREATE_DOCUMENT).setType("application/zip")
                .addCategory(Intent.CATEGORY_OPENABLE).putExtra(Intent.EXTRA_TITLE, name);
        try { host.startActivityForResult(create, EXPORT); }
        catch (RuntimeException e) { pending = null; message(R.string.benchmark_error); }
    }

    void result(Uri uri) {
        String name = pending;
        pending = null;
        if (uri == null || !"content".equals(uri.getScheme()) || name == null) return;
        new Thread(() -> {
            try (InputStream input = new FileInputStream(report(host.getFilesDir(), name));
                 OutputStream output = host.getContentResolver().openOutputStream(uri, "wt")) {
                if (output == null) throw new IOException();
                byte[] buffer = new byte[65536];
                int n;
                while ((n = input.read(buffer)) != -1) output.write(buffer, 0, n);
            } catch (IOException | RuntimeException e) { message(R.string.benchmark_error); return; }
            message(R.string.benchmark_exported);
        }, "Benchmark export").start();
    }
}
