use gpui_kit::actions;

actions!(clv_app, [CloseWindow]);

// Global keyboard shortcuts (F5 = rescan, Ctrl-1..8 = sidebar navigation).
// Named actions rather than inline closures so `cx.bind_keys` and the macOS
// menu can reference the same action types.
actions!(
    clv_app,
    [
        ScanNow,
        NavDashboard,
        NavCleanup,
        NavAgent,
        NavStartup,
        NavProcess,
        NavLargeFiles,
        NavApps,
        NavSettings,
        UndoCleanup,
        ExportReport,
        OpenDiagnostics,
        /// Enter inside the privacy confirmation dialog. Bound in its own key
        /// context so the dialog's default Enter (confirm) cannot delete files
        /// the user did not explicitly click to delete.
        PrivacyEnterCancel
    ]
);
