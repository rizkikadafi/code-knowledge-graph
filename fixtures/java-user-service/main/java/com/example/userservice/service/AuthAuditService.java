package com.example.userservice.service;

import com.example.userservice.model.User;
import com.example.userservice.util.CredentialExtractors;
import org.apache.logging.log4j.LogManager;
import org.apache.logging.log4j.Logger;
import org.springframework.stereotype.Service;

import java.util.function.Function;

@Service
public class AuthAuditService {

    private static final Logger logger = LogManager.getLogger(AuthAuditService.class);

    private final Function<User, String> usernameExtractor;
    private final Function<User, String> passwordExtractor;

    public AuthAuditService() {
        this(CredentialExtractors.USERNAME, CredentialExtractors.PASSWORD);
    }

    public AuthAuditService(Function<User, String> usernameExtractor,
                            Function<User, String> passwordExtractor) {
        this.usernameExtractor = usernameExtractor;
        this.passwordExtractor = passwordExtractor;
    }

    public String describeUser(User user) {
        String username = usernameExtractor.apply(user);
        String maskedPassword = CredentialExtractors.mask(passwordExtractor.apply(user));
        String description = "user=" + username + ", pwd=" + maskedPassword;
        logger.info("Auth audit: {}", description);
        return description;
    }
}


