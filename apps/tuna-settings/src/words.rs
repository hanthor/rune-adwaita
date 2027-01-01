//! What the panels are about and other words for them, from GNOME Settings, for searching.

/// A panel's id, description and keywords.
pub const WORDS: &[(&str, &str, &str)] = &[
    (
        "applications",
        "Control various app permissions and settings",
        "application;flatpak;permission;setting;default;preferred;media;autorun;cd;dvd;usb;audio;video;disc;removable;device;system",
    ),
    (
        "appearance",
        "Change your background image or the UI colors",
        "background;wallpaper;screen;desktop;style;light;dark;appearance",
    ),
    (
        "bluetooth",
        "Turn Bluetooth on and off and connect your devices",
        "share;sharing;bluetooth;obex",
    ),
    (
        "color",
        "Calibrate the color of your devices, such as displays, cameras or printers",
        "color;icc;profile;calibrate;printer;display",
    ),
    (
        "display",
        "Use Night Light and choose how to use connected monitors and projectors",
        "panel;projector;xrandr;screen;resolution;refresh;monitor;night;light;blue;redshift;color;sunset;sunrise",
    ),
    (
        "keyboard",
        "Change keyboard shortcuts and set your typing preferences, keyboard layouts and input sources",
        "shortcut;workspace;window;resize;zoom;contrast;input;source;lock;volume;hotkey;compose;character",
    ),
    (
        "mouse",
        "Change your mouse or touchpad sensitivity and select right or left-handed",
        "trackpad;pointer;click;tap;double;button;trackball;scroll",
    ),
    (
        "windows",
        "Manage preferences for productivity and multitasking",
        "multitasking;multitask;productivity;customize;desktop;hot;corner;workspaces",
    ),
    (
        "network",
        "Control how you connect to the Internet",
        "network;ip;lan;proxy;wan;broadband;modem;bluetooth;vpn;dns",
    ),
    (
        "wifi",
        "Control how you connect to Wi-Fi networks",
        "network;wireless;wi-fi;wifi;ip;lan;broadband;dns;hotspot",
    ),
    (
        "notifications",
        "Control which notifications are displayed and what they show",
        "notifications;banner;message;tray;popup",
    ),
    (
        "online-accounts",
        "Connect to your online accounts and decide what to use them for",
        "google;facebook;twitter;yahoo;web;online;chat;calendar;mail;contact;owncloud;kerberos;imap;smtp;pocket;readitlater",
    ),
    (
        "power",
        "View your battery status and change power saving settings",
        "power;sleep;suspend;hibernate;battery;brightness;dim;blank;monitor;dpms;idle;energy",
    ),
    (
        "printers",
        "Add printers, view printer jobs and decide how you want to print",
        "printer;queue;print;paper;ink;toner",
    ),
    (
        "privacy",
        "Control access to your data and hardware, device security",
        "privacy;screen;lock;private;usage;recent;history;files;temporary;tmp;trash;purge;retain;diagnostics;crash;location;gps;camera;photos;video;webcam;recording;security;firmware;thunderbolt;encryption;disk;passphrase;password;tpm;pin;luks;recovery;secure boot",
    ),
    (
        "search",
        "Control which apps show search results in the Activities Overview",
        "search;find;index;hide;privacy;results",
    ),
    (
        "sharing",
        "Control what you want to share with others",
        "share;sharing;host;name;media;audio;video;pictures;photos;movies;server;renderer",
    ),
    (
        "sound",
        "Change sound levels, inputs, outputs, and alert sounds",
        "card;microphone;volume;fade;balance;bluetooth;headset;audio;output;input",
    ),
    (
        "about",
        "View information about your system",
        "device;system;information;hostname;memory;processor;version;default;application;preferred;cd;dvd;usb;audio;video;disc;removable;media;autorun;winver",
    ),
    (
        "datetime",
        "Change the date and time, including time zone",
        "clock;timezone;location",
    ),
    (
        "system",
        "Language and time settings, system information",
        "device;system;information;details;hostname;memory;processor;version;software;operating;os;model;language;region;country;formats;numbers;units;clock;timezone;date;location;remote;desktop;rdp;vnc;ssh;drive;disk;mount;storage;games",
    ),
    (
        "region",
        "Select your display language and formats",
        "language;layout;keyboard;input",
    ),
    (
        "users",
        "Add or remove users and change your password",
        "login;name;fingerprint;passkey;security key;fido;yubikey;avatar;logo;face;password;parental;restrictions;usage;kid;child",
    ),
    (
        "accessibility",
        "Make it easier to see, hear, type, point and click",
        "keyboard;mouse;a11y;accessibility;universal;access;contrast;cursor;sound;zoom;screen;reader;big;high;large;text;font;size;accessx;sticky;keys;slow;bounce;mouse;double;click;delay;speed;assist;repeat;blink;pointer;find;locate;visual;hearing;audio;typing;animations;overamplification;magnify;magnifier;magnification",
    ),
    (
        "tablet",
        "Set button mappings and adjust stylus sensitivity for graphics tablets",
        "tablet;wacom;stylus;eraser;mouse",
    ),
    (
        "wellbeing",
        "Review and limit the amount of time you spend at the computer screen",
        "wellbeing;screen time;breaks;break reminders;health breaks;daily usage;screen limits;usage limit",
    ),
    (
        "wwan",
        "Configure Telephony and mobile data connections",
        "cellular;wwan;telephony;sim;mobile",
    ),
];
