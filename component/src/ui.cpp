#include "stdafx.h"
#include "mdplay_abi.h"
#include "timing.h"
#include "dui.h"

// {6D0F3A52-7C1E-4B9A-8E21-5A4C9B7D1F30}
static const GUID guid_mdplay_ui = { 0x6d0f3a52, 0x7c1e, 0x4b9a, { 0x8e, 0x21, 0x5a, 0x4c, 0x9b, 0x7d, 0x1f, 0x30 } };

namespace {
	class mdplay_user_interface : public user_interface_v3 {
	public:
		const char* get_name() override { return "mdplay"; }
		GUID get_guid() override { return guid_mdplay_ui; }

		fb2k::hwnd_t init(HookProc_t hook) override {
			// The cost of creating mdplay's window: mdp_ui_init runs App::new, the first load and the
			// group pass when it runs on the main thread. The first WM_PAINT comes later, from
			// foobar2000's message loop, and is not in this figure. Reported only with
			// MDPLAY_LOG_TIMING set; QueryPerformanceCounter and the arithmetic cannot throw.
			LARGE_INTEGER freq, from, to;
			QueryPerformanceFrequency(&freq);
			QueryPerformanceCounter(&from);
			void* wnd = mdp_ui_init(reinterpret_cast<mdp_hook_proc>(hook), 0);
			QueryPerformanceCounter(&to);
			const double ms = freq.QuadPart > 0
				? (double)(to.QuadPart - from.QuadPart) * 1000.0 / (double)freq.QuadPart
				: 0.0;
			mdplay_timing("mdplay timing: ui_init %.2f ms", ms);
			if (!wnd) throw std::runtime_error("mdplay: could not create the main window");
			mdplay_dui_parent(static_cast<HWND>(wnd));
			return static_cast<fb2k::hwnd_t>(wnd);
		}
		void shutdown() override { mdp_ui_shutdown(); mdp_host_shutdown(); }
		// Both written to the timing log (MDPLAY_LOG_TIMING), so a run can see who asked.
		void activate() override { mdplay_timing("mdplay: foobar2000 asked to activate the window"); mdp_ui_activate(); }
		void hide() override { mdplay_timing("mdplay: foobar2000 asked to hide the window"); mdp_ui_hide(); }
		bool is_visible() override { return mdp_ui_is_visible() != 0; }
		void override_statusbar_text(const char* text) override { mdp_ui_override_status(text); }
		void revert_statusbar_text() override { mdp_ui_override_status(nullptr); }
		void show_now_playing() override { mdp_ui_show_now_playing(); }
		bool query_capability(const GUID&) override { return false; }
		// foobar2000 answers every ui_config_manager query with this while mdplay is the UI: the
		// elements' own dark mode hooks, their controls and core dialogs follow mdplay (D-057).
		ui_config_manager::ptr get_config_manager() override { return mdplay_config_manager_get(); }
	};

	static user_interface_factory<mdplay_user_interface> g_factory;
}
