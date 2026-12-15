#include "tainah.h"
#ifdef NDEBUG
#undef NDEBUG
#endif
#include <cassert>
#include <cstdio>
#include <cmath>
#include <cstdint>
#include <algorithm>
#include <vector>
#include <thread>
#include <filesystem>
#include <fstream>
#include <cstdlib>
static int32_t cancel(void *context) { return *static_cast<bool *>(context) ? 1 : 0; }

// Measure the rendered period, rather than merely checking that two renders
// differ. Search around the requested note and refine the correlation peak.
static double measured_pitch(const lt_pcm &pcm, double expected) {
    const int first = static_cast<int>(pcm.sample_rate * 0.15);
    const int count = static_cast<int>(pcm.sample_rate * 0.20);
    const int low = std::max(2, static_cast<int>(pcm.sample_rate / expected / 1.15));
    const int high = static_cast<int>(pcm.sample_rate / expected * 1.15);
    assert(first + count + high + 1 < pcm.length);
    auto correlation = [&](int lag) {
        double xy = 0, xx = 0, yy = 0;
        for (int i = first; i < first + count; ++i) {
            const double x = pcm.samples[i], y = pcm.samples[i + lag];
            xy += x * y; xx += x * x; yy += y * y;
        }
        return xy / std::sqrt(std::max(1e-30, xx * yy));
    };
    int peak = low;
    for (int lag = low + 1; lag <= high; ++lag)
        if (correlation(lag) > correlation(peak)) peak = lag;
    assert(peak > low && peak < high);
    const double a = correlation(peak - 1), b = correlation(peak), c = correlation(peak + 1);
    assert(b > 0.8);
    const double fraction = 0.5 * (a - c) / (a - 2 * b + c);
    return pcm.sample_rate / (peak + fraction);
}

int main() {
    const auto cache_dir = std::filesystem::temp_directory_path() / "tainah-rt-abi-cache";
    std::filesystem::remove_all(cache_dir);
#if defined(_WIN32)
    _putenv_s("TAINAH_ANALYSIS_CACHE_DIR", cache_dir.string().c_str());
#else
    setenv("TAINAH_ANALYSIS_CACHE_DIR", cache_dir.string().c_str(), 1);
#endif
    assert(lt_abi_version() == LT_ABI_VERSION);
    assert(lt_render_options_size() == sizeof(lt_render_options));
    lt_pcm output{}; output.struct_size = sizeof(output);
    lt_error error{}; error.struct_size = sizeof(error);
    assert(lt_render(nullptr, &output, &error) == 1 && error.code == 1);
    std::vector<float> sample(22050);
    lt_render_options options{};
    options.struct_size = sizeof(options); options.sample_rate = 44100;
    options.input = sample.data(); options.input_length = sample.size();
    options.duration_ms = 1500; options.pitch_hz = 220;
    options.consonant_ms = 100;
    options.frame_period_ms = 5; options.f0_floor = 71; options.f0_ceiling = 1760;
    options.f0_method = 1;
    assert(lt_render(&options, &output, &error) == 5 && error.code == 5);
    bool stop = true; options.cancel = cancel; options.cancel_user_data = &stop;
    sample[1] = 0.5f;
    assert(lt_render(&options, &output, &error) == 2 && error.code == 2);
    stop = false;
    std::filesystem::remove_all(cache_dir);
    uint32_t noise_state = 17;
    for (size_t i = 0; i < sample.size(); ++i) {
        noise_state = noise_state * 1664525u + 1013904223u;
        const double noise = (noise_state / double(UINT32_MAX) - 0.5) * 0.006;
        const double phase = 2 * 3.141592653589793 * 220 * i / 44100;
        double voiced = 0;
        for (int harmonic = 1; harmonic <= 30; ++harmonic) voiced += std::sin(harmonic * phase) / harmonic;
        sample[i] = (0.06f + 0.10f * i / sample.size()) * voiced + noise;
    }
    assert(lt_render(&options, &output, &error) == 0);
    assert(output.length == 66150 && output.sample_rate == 44100);
    double peak = 0; for (size_t i = 0; i < output.length; ++i) peak = std::max(peak, double(std::abs(output.samples[i])));
    assert(peak > 1e-5);
    assert(std::distance(std::filesystem::directory_iterator(cache_dir), std::filesystem::directory_iterator{}) == 1);
    double tail_energy = 0;
    for (size_t i = output.length - 4410; i < output.length; ++i) tail_energy += output.samples[i] * output.samples[i];
    assert(tail_energy > 1e-6); // the extra second must have WORLD coverage
    std::vector<float> baseline(output.samples, output.samples + output.length);
    lt_pcm_free(&output);


    // Backward-compatibility: callers passing earlier struct sizes must render bit-identical PCM.
    const uint32_t current_options_size = options.struct_size;
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, target_consonant_ms));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, consonant_adjustment));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, formant_shift));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, f1_ratio));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, f3_ratio));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, tension));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = static_cast<uint32_t>(offsetof(lt_render_options, deesser));
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    options.struct_size = current_options_size;

    lt_cache_clear_memory(); // Read the serialized analysis on the next call.
    assert(lt_render(&options, &output, &error) == 0);
    assert(output.length == baseline.size());
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    const auto cache_file = std::filesystem::directory_iterator(cache_dir)->path();
    { std::ofstream corrupt(cache_file, std::ios::binary | std::ios::trunc); corrupt << "bad"; }
    lt_cache_clear_memory();
    assert(lt_render(&options, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);
    std::vector<std::thread> workers;
    for (int worker = 0; worker < 4; ++worker) workers.emplace_back([&] {
        lt_pcm concurrent{}; concurrent.struct_size = sizeof(concurrent);
        lt_error detail{}; detail.struct_size = sizeof(detail);
        assert(lt_render(&options, &concurrent, &detail) == 0);
        assert(concurrent.length == baseline.size());
        for (size_t i = 0; i < concurrent.length; ++i) assert(concurrent.samples[i] == baseline[i]);
        lt_pcm_free(&concurrent);
    });
    for (auto &worker : workers) worker.join();

    // Multi-core determinism: distinct uncached inputs running full WORLD
    // analysis (Harvest/CheapTrick/D4C) + Synthesis concurrently across threads
    // must produce bit-identical PCM to sequential baselines.
    {
        constexpr int kThreads = 4;
        std::vector<std::vector<float>> inputs(kThreads, sample);
        std::vector<std::vector<float>> expected_pcms(kThreads);
        for (int t = 0; t < kThreads; ++t) {
            inputs[t][200 + t] += 0.002f * (t + 1);
            auto opt = options;
            opt.duration_ms = 500;
            opt.input = inputs[t].data();
            opt.input_length = inputs[t].size();
            opt.pitch_hz = 220.0 + t * 25.0;
            lt_pcm seq{}; seq.struct_size = sizeof(seq);
            lt_error detail{}; detail.struct_size = sizeof(detail);
            assert(lt_render(&opt, &seq, &detail) == 0);
            expected_pcms[t].assign(seq.samples, seq.samples + seq.length);
            lt_pcm_free(&seq);
        }
        lt_cache_clear_memory();
        std::filesystem::remove_all(cache_dir);
        std::vector<std::thread> parallel_workers;
        for (int t = 0; t < kThreads; ++t) {
            parallel_workers.emplace_back([&, t] {
                auto opt = options;
                opt.duration_ms = 500;
                opt.input = inputs[t].data();
                opt.input_length = inputs[t].size();
                opt.pitch_hz = 220.0 + t * 25.0;
                lt_pcm par{}; par.struct_size = sizeof(par);
                lt_error detail{}; detail.struct_size = sizeof(detail);
                assert(lt_render(&opt, &par, &detail) == 0);
                assert(par.length == expected_pcms[t].size());
                for (size_t i = 0; i < par.length; ++i) {
                    assert(par.samples[i] == expected_pcms[t][i]);
                }
                lt_pcm_free(&par);
            });
        }
        for (auto &w : parallel_workers) w.join();
    }

    // Byte-bounded LRU cache eviction test:
    // Each 0.5s 44.1kHz WORLD analysis (~101 frames x 1025 bins x 2 matrices x 8 bytes) is ~1.65 MiB.
    // A 4 MiB limit holds 2 entries (A, B) but evicts the least-recently-used entry when C is added.
    {
        auto set_env = [](const char *k, const char *v) {
#if defined(_WIN32)
            _putenv_s(k, v ? v : "");
#else
            if (v) setenv(k, v, 1); else unsetenv(k);
#endif
        };
        const auto lru_dir = std::filesystem::temp_directory_path() / "tainah-rt-abi-lru-cache";
        std::filesystem::remove_all(lru_dir);
        set_env("TAINAH_ANALYSIS_CACHE_DIR", lru_dir.string().c_str());
        set_env("TAINAH_ANALYSIS_CACHE_MAX_BYTES", "4194304"); // 4 MiB (~2 models)
        lt_cache_clear_memory();

        auto make_sample = [&](float delta) {
            auto s = sample;
            s[50] += delta;
            return s;
        };
        auto sA = make_sample(0.011f);
        auto sB = make_sample(0.022f);
        auto sC = make_sample(0.033f);
        auto render_one = [&](const std::vector<float> &s) {
            auto opt = options;
            opt.duration_ms = 250;
            opt.input = s.data();
            opt.input_length = s.size();
            lt_pcm pcm{}; pcm.struct_size = sizeof(pcm);
            lt_error detail{}; detail.struct_size = sizeof(detail);
            assert(lt_render(&opt, &pcm, &detail) == 0);
            lt_pcm_free(&pcm);
        };
        auto disk_count = [&]() -> size_t {
            if (!std::filesystem::exists(lru_dir)) return 0;
            return static_cast<size_t>(std::distance(
                std::filesystem::directory_iterator(lru_dir),
                std::filesystem::directory_iterator{}));
        };

        render_one(sA); // RAM: [A]
        render_one(sB); // RAM: [B, A]
        assert(disk_count() == 2);
        std::filesystem::remove_all(lru_dir);

        // Touch A -> RAM order becomes [A, B], still hits RAM (0 disk writes).
        render_one(sA);
        assert(disk_count() == 0);

        // Insert C -> exceeds 4 MiB, so LRU (B) must be evicted; RAM: [C, A].
        render_one(sC);
        assert(disk_count() == 1);

        // A must still be in RAM (no new disk file).
        render_one(sA);
        assert(disk_count() == 1);

        // B was evicted from RAM and disk was cleared -> must re-analyze and write disk file.
        render_one(sB);
        assert(disk_count() == 2);

        // Zero budget disables RAM caching cleanly without crashing.
        lt_cache_clear_memory();
        std::filesystem::remove_all(lru_dir);
        set_env("TAINAH_ANALYSIS_CACHE_MAX_BYTES", "0");
        render_one(sA);
        assert(disk_count() == 1);
        std::filesystem::remove_all(lru_dir);
        render_one(sA);
        assert(disk_count() == 1);

        // Negative / invalid env var must fall back to default 256 MiB (not wrap or crash).
        lt_cache_clear_memory();
        std::filesystem::remove_all(lru_dir);
        set_env("TAINAH_ANALYSIS_CACHE_MAX_BYTES", "-1");
        render_one(sA);
        std::filesystem::remove_all(lru_dir);
        render_one(sA);
        assert(disk_count() == 0);

        lt_cache_clear_memory();
        std::filesystem::remove_all(lru_dir);
        set_env("TAINAH_ANALYSIS_CACHE_MAX_BYTES", nullptr);
        set_env("TAINAH_ANALYSIS_CACHE_DIR", cache_dir.string().c_str());
        // Restore baseline disk cache state expected by later assertions.
        std::filesystem::remove_all(cache_dir);
        assert(lt_render(&options, &output, &error) == 0);
        lt_pcm_free(&output);
    }
    auto differs = [&](lt_render_options changed) {
        lt_pcm variant{}; variant.struct_size = sizeof(variant);
        lt_error detail{}; detail.struct_size = sizeof(detail);
        assert(lt_render(&changed, &variant, &detail) == 0);
        assert(variant.length == baseline.size());
        double sum = 0;
        for (size_t i = 0; i < variant.length; ++i) sum += std::abs(variant.samples[i] - baseline[i]);
        lt_pcm_free(&variant);
        if (sum <= 0.01) std::fprintf(stderr, "unchanged variant: g=%g t=%g B=%g H=%g P=%g C=%g loop=%g tension=%g deesser=%g growl=%g sat=%g hum=%g sum=%g\n",
            changed.gender, changed.pitch_cents, changed.breathiness, changed.high_frequency_cutoff,
            changed.formant_shift, changed.consonant_adjustment, changed.loop_start_ms,
            changed.tension, changed.deesser, changed.growl, changed.saturation, changed.humanize, sum);
        assert(sum > 0.01);
    };
    // Equivalent oto.ini positive and negative cutoffs select the same source
    // region, including when offset and target consonant timing are nonzero.
    auto region = options;
    region.offset_ms = 70; region.cutoff_ms = -350;
    region.has_target_consonant = 1; region.target_consonant_ms = 50;
    assert(lt_render(&region, &output, &error) == 0);
    std::vector<float> cropped(output.samples, output.samples + output.length);
    lt_pcm_free(&output);
    region.cutoff_ms = 80;
    assert(lt_render(&region, &output, &error) == 0);
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == cropped[i]);
    lt_pcm_free(&output);
    auto invalid = options;
    invalid.has_target_consonant = 1;
    invalid.target_consonant_ms = -1;
    assert(lt_render(&invalid, &output, &error) == 1);
    invalid.target_consonant_ms = std::nan("");
    assert(lt_render(&invalid, &output, &error) == 1);
    auto variant = options;
    variant.gender = 50; differs(variant);
    variant = options; variant.pitch_cents = 100; differs(variant);
    variant = options; variant.breathiness = 50; differs(variant);
    variant = options; variant.high_frequency_cutoff = 3000; differs(variant);
    variant = options; variant.formant_shift = 60; differs(variant);
    variant = options; variant.consonant_adjustment = 100; differs(variant);
    variant = options; variant.consonant_adjustment = -100; differs(variant);
    variant = options; variant.loop_start_ms = 70; variant.loop_end_ms = 350; variant.tail_start_ms = 450; differs(variant);

    // High-level acoustic models:
    variant = options; variant.tension = 50; differs(variant);
    variant = options; variant.tension = -50; differs(variant);
    variant = options; variant.airiness = 60; differs(variant);
    variant = options; variant.warmth = 50; differs(variant);
    variant = options; variant.warmth = -50; differs(variant);
    variant = options; variant.attack_edge = 75; differs(variant);
    variant = options; variant.attack_edge = -75; differs(variant);
    variant = options; variant.modulation_depth = 50; differs(variant);

    // State-of-the-art additions: deesser, growl, saturation, humanize, adaptive_larynx
    variant = options; variant.deesser = 50; differs(variant);
    variant = options; variant.growl = 40; differs(variant);
    variant = options; variant.saturation = 35; differs(variant);
    variant = options; variant.saturation = -35; differs(variant);
    variant = options; variant.humanize = 45; differs(variant);

    // Adaptive larynx: when pitch-shifted, adaptive larynx scales vocal tract dynamically
    {
        variant = options; variant.pitch_cents = 300;
        lt_pcm shifted_base{}; shifted_base.struct_size = sizeof(shifted_base);
        assert(lt_render(&variant, &shifted_base, &error) == 0);
        variant.adaptive_larynx = 50;
        lt_pcm shifted_larynx{}; shifted_larynx.struct_size = sizeof(shifted_larynx);
        assert(lt_render(&variant, &shifted_larynx, &error) == 0);
        double ldiff = 0;
        for (size_t i = 0; i < shifted_larynx.length; ++i) ldiff += std::abs(shifted_larynx.samples[i] - shifted_base.samples[i]);
        assert(ldiff > 0.01);
        lt_pcm_free(&shifted_base);
        lt_pcm_free(&shifted_larynx);
    }

    // Vowel formant warp: neutral ratios are bit-identical to baseline.
    variant = options; variant.has_vowel_formant = 1; variant.f1_ratio = 1.0; variant.f2_ratio = 1.0;
    assert(lt_render(&variant, &output, &error) == 0);
    assert(output.length == baseline.size());
    for (size_t i = 0; i < output.length; ++i) assert(output.samples[i] == baseline[i]);
    lt_pcm_free(&output);

    // Formant movements change PCM.
    variant.f1_ratio = 0.7; variant.f2_ratio = 1.4; differs(variant);
    variant = options; variant.has_vowel_formant = 1; variant.f1_ratio = 1.0; variant.f2_ratio = 1.0;
    variant.f3_ratio = 0.68; differs(variant);
    variant = options; variant.has_vowel_formant = 1; variant.f1_ratio = 1.0; variant.f2_ratio = 1.0;
    variant.nasality = 0.85; differs(variant);
    variant = options; variant.has_vowel_formant = 1; variant.f1_ratio = 1.0; variant.f2_ratio = 1.0;
    variant.singers_formant = 0.75; differs(variant);

    // Out of range validation.
    variant.f1_ratio = 3.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.tension = 150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.airiness = -5.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.warmth = 150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.attack_edge = -150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.modulation_depth = 150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.deesser = 150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.growl = -10.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.saturation = 150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.humanize = -5.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);
    variant = options; variant.adaptive_larynx = 150.0;
    assert(lt_render(&variant, &output, &error) == 1 && error.code == 1);

    // Formant extraction API verification.
    lt_formant_analysis analysis{}; analysis.struct_size = sizeof(analysis);
    assert(lt_analyze_formants(&options, &analysis, &error) == 0);
    assert(analysis.f0_hz > 200 && analysis.f0_hz < 240);
    assert(analysis.f1_hz > 0 && analysis.f1_hz < analysis.f2_hz && analysis.f2_hz < analysis.f3_hz);
    assert(analysis.envelope_len == LT_FORMANT_ENVELOPE_POINTS && analysis.envelope_max_hz > 0);

    variant = options; variant.f0_method = 2;
    const int dio_status = lt_render(&variant, &output, &error);
    // A detector may reject a synthetic fixture, but must report invalid PCM
    // explicitly rather than returning silence.
    assert(dio_status == 0 || (dio_status == 4 && error.code == 4));
    if (dio_status != 0) assert(std::string(error.message).find("non-finite") != std::string::npos);
    lt_pcm_free(&output);
    sample[100] += 0.001f;
    assert(lt_render(&options, &output, &error) == 0);
    lt_pcm_free(&output);
    assert(std::distance(std::filesystem::directory_iterator(cache_dir), std::filesystem::directory_iterator{}) == 3);
    // Analysis bounds describe the recording, not the notes we can sing.
    // A source around A3 must remain in tune across every chromatic target,
    // including notes below/above its deliberately narrow detection range.
    double max_pitch_error = 0;
    for (int midi = 45; midi <= 84; ++midi) {
        auto chromatic = options;
        chromatic.duration_ms = 750;
        chromatic.f0_floor = 160;
        chromatic.f0_ceiling = 300;
        chromatic.pitch_hz = 440 * std::pow(2.0, (midi - 69) / 12.0);
        // Also verify that flag tuning and the pitch curve each apply once.
        chromatic.pitch_cents = 25;
        lt_pitch_point bend{0, 25, 1};
        chromatic.pitch_points = &bend;
        chromatic.pitch_point_count = 1;
        const double expected = chromatic.pitch_hz * std::pow(2.0, 50.0 / 1200.0);
        assert(lt_render(&chromatic, &output, &error) == 0);
        const double cents = 1200 * std::log2(measured_pitch(output, expected) / expected);
        max_pitch_error = std::max(max_pitch_error, std::abs(cents));
        assert(std::abs(cents) < 3.0);
        lt_pcm_free(&output);
    }
    std::printf("Chromatic tuning: 40 notes, maximum error %.3f cents\n", max_pitch_error);

    lt_pitch_point curve[] = {{0, 0}, {1500, 700}};
    options.pitch_points = curve; options.pitch_point_count = 2;
    options.gender = 50; options.breathiness = 30; options.high_frequency_cutoff = 4000;
    options.loop_start_ms = 70; options.loop_end_ms = 350; options.tail_start_ms = 450;
    assert(lt_render(&options, &output, &error) == 0);
    assert(output.length == baseline.size());
    double difference = 0;
    for (size_t i = 0; i < output.length; ++i) difference += std::abs(output.samples[i] - baseline[i]);
    assert(difference > 1.0);
    lt_pcm_free(&output);
    options.cutoff_ms = -5; options.offset_ms = 1000;
    assert(lt_render(&options, &output, &error) == 3 && error.code == 3);
    std::filesystem::remove_all(cache_dir);
}
