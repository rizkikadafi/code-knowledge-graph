package com.example.userservice.util;

import com.example.userservice.model.User;

import java.util.function.Function;

public final class CredentialExtractors {

    private CredentialExtractors() {}

    public static final Function<User, String> USERNAME = User::getUsername;
    public static final Function<User, String> PASSWORD = User::getPassword;

    public static String mask(String value) {
        if (value == null || value.isEmpty()) {
            return "";
        }
        int unmasked = Math.min(2, value.length());
        StringBuilder sb = new StringBuilder(value.length());
        sb.append(value, 0, unmasked);
        for (int i = unmasked; i < value.length(); i++) {
            sb.append('*');
        }
        return sb.toString();
    }
}


